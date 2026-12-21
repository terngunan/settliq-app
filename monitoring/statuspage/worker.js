/**
 * Cloudflare Worker — status.settliq.xyz
 *
 * Routes:
 *   GET /          → serves the status page HTML (with API_BASE injected)
 *   GET /api/status → proxies GET https://api.settliq.xyz/api/v1/health/admin
 *                     (avoids CORS issues; adds cache-control)
 *
 * Deploy:
 *   wrangler deploy
 *
 * Environment variables (set in wrangler.toml or Cloudflare dashboard):
 *   API_ORIGIN  = https://api.settliq.xyz   (no trailing slash)
 */

// ─── HTML is inlined at build time via wrangler's text_blobs or fetched ───────
// For simplicity we import it as a string. In wrangler.toml add:
//   [text_blobs]
//   STATUS_HTML = "index.html"
// Then reference it as STATUS_HTML below.
// If you prefer, replace with a fetch to your CDN.

export default {
  async fetch(request, env, ctx) {
    const url = new URL(request.url);
    const method = request.method.toUpperCase();

    // ── Proxy: /api/status → upstream /api/v1/health/admin ───────────────────
    if (url.pathname === '/api/status') {
      if (method !== 'GET' && method !== 'HEAD') {
        return methodNotAllowed('GET, HEAD');
      }
      return proxyHealthAdmin(env, method === 'HEAD');
    }

    // ── Status page HTML ──────────────────────────────────────────────────────
    if (url.pathname === '/' || url.pathname === '/index.html') {
      if (method !== 'GET' && method !== 'HEAD') {
        return methodNotAllowed('GET, HEAD');
      }
      return serveStatusPage(env, method === 'HEAD');
    }

    // ── Favicon (prevent 404 noise) ───────────────────────────────────────────
    if (url.pathname === '/favicon.ico') {
      return new Response(null, { status: 204 });
    }

    return new Response('Not found', { status: 404 });
  },
};

// ─── Proxy /api/v1/health/admin ───────────────────────────────────────────────
async function proxyHealthAdmin(env, headOnly = false) {
  const apiOrigin = env.API_ORIGIN ?? 'https://api.settliq.xyz';
  const parsedTtl = Number.parseInt(env.CACHE_TTL_SECONDS ?? '30', 10);
  const cacheTtl = Number.isFinite(parsedTtl) && parsedTtl > 0 ? parsedTtl : 30;
  const cache = typeof caches !== 'undefined' ? caches.default : null;
  const isCacheable = request.method === 'GET';
  const cacheKey = new Request(new URL('/api/status', request.url).toString(), {
    method: 'GET',
  });

  if (isCacheable && cache) {
    const cached = await cache.match(cacheKey);
    if (cached) {
      const headers = new Headers(cached.headers);
      headers.set('X-Cache', 'HIT');
      return new Response(cached.body, {
        status: cached.status,
        statusText: cached.statusText,
        headers,
      });
    }
  }

  let upstreamRes;
  try {
    upstreamRes = await fetch(`${apiOrigin}/api/v1/health/admin`, {
      headers: { Accept: 'application/json' },
      // Fail fast (5s) instead of the 30s default subrequest limit so a stalled
      // upstream doesn't hang the worker and exhaust concurrent execution.
      signal: AbortSignal.timeout(5000),
    });
  } catch (err) {
    // Network-level failure or timeout — API is unreachable.
    // Never cache outage responses; clear any stale entry so recovery is immediate.
    if (isCacheable && cache) {
      await cache.delete(cacheKey);
    }
    return jsonResponse(
      {
        status: 'down',
        timestamp: new Date().toISOString(),
        components: {
          database: { status: 'down', latency: 0 },
          stellar:  { status: 'down', latency: 0 },
          soroban:  { status: 'down', latency: 0 },
          disk:     { status: 'down', latency: 0 },
          memory:   { status: 'down', latency: 0 },
        },
        error: 'API unreachable',
      },
      503,
      {},
      headOnly,
    );
  }

  // Parse body regardless of status code (/health/admin returns 503 with body
  // when critical components are down)
  let body;
  try {
    body = await upstreamRes.json();
  } catch {
    body = null;
  }

  // Validate the health envelope. Malformed JSON (e.g. a 200 HTML error page)
  // or valid JSON with an unrelated shape must not be forwarded as a healthy
  // 200 — normalize to a documented 502 Bad Gateway with a bounded payload.
  const normalized = normalizeHealthEnvelope(body);
  if (!normalized) {
    return jsonResponse(
      {
        status: 'down',
        timestamp: new Date().toISOString(),
        components: {
          database: { status: 'down', latency: 0 },
          stellar:  { status: 'down', latency: 0 },
          soroban:  { status: 'down', latency: 0 },
          disk:     { status: 'down', latency: 0 },
          memory:   { status: 'down', latency: 0 },
        },
        error: 'Invalid upstream response',
      },
      502,
      {
        'Cache-Control': 'public, max-age=30, s-maxage=30',
      },
      headOnly,
    );
  }

  // Preserve the upstream status for valid envelopes (e.g. 503 when critical
  // components are down), but only forward a bounded, known status code.
  const status = upstreamRes.status >= 200 && upstreamRes.status <= 599
    ? upstreamRes.status
    : 502;

  return jsonResponse(normalized, status, {
    // Cache for 30 seconds at the edge — status page polls every 60s so this
    // halves upstream load while keeping data fresh enough.
    'Cache-Control': 'public, max-age=30, s-maxage=30',
  }, headOnly);
}

// ─── Health envelope validation ───────────────────────────────────────────────
const COMPONENT_KEYS = ['database', 'stellar', 'soroban', 'disk', 'memory'];
const COMPONENT_STATUSES = new Set(['up', 'down', 'degraded']);
const OVERALL_STATUSES = new Set(['up', 'down', 'degraded']);

/**
 * Validate and normalize an upstream health payload into a bounded public
 * envelope. Returns null when the payload is not a recognizable health report.
 */
function normalizeHealthEnvelope(body) {
  if (!body || typeof body !== 'object' || Array.isArray(body)) return null;

  const status = typeof body.status === 'string' ? body.status : null;
  if (!status || !OVERALL_STATUSES.has(status)) return null;

  const components = {};
  const rawComponents = body.components;
  if (rawComponents && typeof rawComponents === 'object' && !Array.isArray(rawComponents)) {
    for (const key of COMPONENT_KEYS) {
      const comp = rawComponents[key];
      if (!comp || typeof comp !== 'object' || Array.isArray(comp)) continue;
      const compStatus = typeof comp.status === 'string' && COMPONENT_STATUSES.has(comp.status)
        ? comp.status
        : 'down';
      const latency = typeof comp.latency === 'number' && Number.isFinite(comp.latency)
        ? Math.max(0, Math.round(comp.latency))
        : 0;
      components[key] = { status: compStatus, latency };
    }
  }

  // Require at least one recognized component so unrelated JSON shapes are
  // rejected rather than forwarded as a healthy report.
  if (Object.keys(components).length === 0) return null;

  const timestamp = typeof body.timestamp === 'string' && body.timestamp.length <= 64
    ? body.timestamp
    : new Date().toISOString();

  const normalized = { status, timestamp, components };
  if (typeof body.error === 'string' && body.error.length > 0) {
    normalized.error = body.error.slice(0, 200);
  }
  return normalized;
}

// ─── Serve status page HTML ───────────────────────────────────────────────────
async function serveStatusPage(env, headOnly = false) {
  // STATUS_HTML is bound as a text blob in wrangler.toml and is available on
  // the env object in ES module workers (not on the global scope).
  // Fallback: serve a minimal stub when the binding is absent (local dev).
  const html = env.STATUS_HTML ?? (await fetchFallbackHtml());

  // Inject the API base so the page calls /api/status (this worker's proxy)
  // instead of the real API directly — avoids CORS entirely.
  const injected = html.replace(
    "window.__API_BASE__ || 'https://api.settliq.xyz'",
    "window.__API_BASE__ || ''",  // empty string → relative URL /api/status
  ).replace(
    "`${API_BASE}/health/admin`",
    "`${API_BASE}/api/status`",
  );

  const apiOrigin = env.API_ORIGIN ?? 'https://api.settliq.xyz';
  const csp = [
    "default-src 'self'",
    `script-src 'self' ${apiOrigin}`,
    `connect-src 'self' ${apiOrigin}`,
    "style-src 'self' 'unsafe-inline'",
    "img-src 'self' data:",
    "base-uri 'self'",
    "form-action 'self'",
    "frame-ancestors 'none'",
  ].join('; ');

  return new Response(headOnly ? null : injected, {
    headers: {
      'Content-Type': 'text/html; charset=utf-8',
      'Cache-Control': 'public, max-age=60',
      'X-Content-Type-Options': 'nosniff',
      'X-Frame-Options': 'DENY',
      'Referrer-Policy': 'strict-origin-when-cross-origin',
      'Content-Security-Policy': csp,
    },
  });
}

// ─── Helpers ──────────────────────────────────────────────────────────────────
function methodNotAllowed(allow) {
  return new Response('Method Not Allowed', {
    status: 405,
    headers: {
      'Allow': allow,
      'Content-Type': 'text/plain; charset=utf-8',
    },
  });
}

function jsonResponse(body, status = 200, extraHeaders = {}, headOnly = false) {
  return new Response(headOnly ? null : JSON.stringify(body), {
    status,
    headers: {
      'Content-Type': 'application/json',
      'Access-Control-Allow-Origin': '*',
      ...extraHeaders,
    },
  });
}

async function fetchFallbackHtml() {
  // Only used in local wrangler dev when text_blobs aren't available
  return '<html><body>Status page loading...</body></html>';
}
