import assert from 'node:assert/strict';
import test from 'node:test';
import worker from './worker.js';

function createMockCache(nowMs) {
  const store = new Map();

  return {
    async match(request) {
      const key = typeof request === 'string' ? request : request.url;
      const entry = store.get(key);
      if (!entry) return undefined;
      if (nowMs() >= entry.expiresAt) {
        store.delete(key);
        return undefined;
      }
      return new Response(entry.body, {
        status: entry.status,
        statusText: entry.statusText,
        headers: new Headers(entry.headers),
      });
    },

    async put(request, response) {
      const key = typeof request === 'string' ? request : request.url;
      const cc = response.headers.get('Cache-Control') ?? '';
      if (cc.includes('no-store')) return;

      const sMaxAgeMatch = cc.match(/s-maxage=(\d+)/);
      const maxAgeMatch = cc.match(/max-age=(\d+)/);
      const ttlSeconds = sMaxAgeMatch
        ? Number.parseInt(sMaxAgeMatch[1], 10)
        : maxAgeMatch
          ? Number.parseInt(maxAgeMatch[1], 10)
          : 0;

      if (ttlSeconds <= 0) return;

      const body = await response.text();
      store.set(key, {
        body,
        status: response.status,
        statusText: response.statusText,
        headers: Array.from(response.headers.entries()),
        expiresAt: nowMs() + ttlSeconds * 1000,
      });
    },

    async delete(request) {
      const key = typeof request === 'string' ? request : request.url;
      return store.delete(key);
    },
  };
}

test('GET /api/status caches healthy responses within freshness window and expires after TTL', async () => {
  let clock = 1_700_000_000_000;
  let upstreamCalls = 0;

  const originalCaches = globalThis.caches;
  const originalFetch = globalThis.fetch;

  globalThis.caches = { default: createMockCache(() => clock) };
  globalThis.fetch = async (url) => {
    assert.equal(url, 'https://stub.internal/api/v1/health/admin');
    upstreamCalls += 1;
    return new Response(
      JSON.stringify({ status: 'ok', call: upstreamCalls }),
      {
        status: 200,
        headers: { 'Content-Type': 'application/json' },
      },
    );
  };

  try {
    const env = { API_ORIGIN: 'https://stub.internal', CACHE_TTL_SECONDS: '30' };

    // First read: MISS -> hits upstream once
    const r1 = await worker.fetch(new Request('https://status.settliq.xyz/api/status'), env);
    assert.equal(r1.status, 200);
    assert.equal(r1.headers.get('X-Cache'), 'MISS');
    assert.equal(r1.headers.get('Cache-Control'), 'public, max-age=30, s-maxage=30');
    assert.deepEqual(await r1.json(), { status: 'ok', call: 1 });
    assert.equal(upstreamCalls, 1);

    // Consecutive read 10s later (within 30s TTL): HIT -> does not call upstream
    clock += 10_000;
    const r2 = await worker.fetch(new Request('https://status.settliq.xyz/api/status'), env);
    assert.equal(r2.status, 200);
    assert.equal(r2.headers.get('X-Cache'), 'HIT');
    assert.deepEqual(await r2.json(), { status: 'ok', call: 1 });
    assert.equal(upstreamCalls, 1);

    // Read after 30s TTL expires: MISS -> probes upstream for fresh observation
    clock += 21_000;
    const r3 = await worker.fetch(new Request('https://status.settliq.xyz/api/status'), env);
    assert.equal(r3.status, 200);
    assert.equal(r3.headers.get('X-Cache'), 'MISS');
    assert.deepEqual(await r3.json(), { status: 'ok', call: 2 });
    assert.equal(upstreamCalls, 2);
  } finally {
    globalThis.caches = originalCaches;
    globalThis.fetch = originalFetch;
  }
});

test('failure responses are not cached and fresh healthy observations replace outages', async () => {
  let clock = 1_700_000_000_000;
  let upstreamCalls = 0;
  let healthy = false;

  const originalCaches = globalThis.caches;
  const originalFetch = globalThis.fetch;

  globalThis.caches = { default: createMockCache(() => clock) };
  globalThis.fetch = async () => {
    upstreamCalls += 1;
    if (!healthy) {
      return new Response(JSON.stringify({ status: 'down' }), {
        status: 503,
        headers: { 'Content-Type': 'application/json' },
      });
    }
    return new Response(JSON.stringify({ status: 'ok', recoveredAt: upstreamCalls }), {
      status: 200,
      headers: { 'Content-Type': 'application/json' },
    });
  };

  try {
    const env = { API_ORIGIN: 'https://stub.internal' };

    // Initial outage: 503 with no-store and BYPASS
    const r1 = await worker.fetch(new Request('https://status.settliq.xyz/api/status'), env);
    assert.equal(r1.status, 503);
    assert.equal(r1.headers.get('Cache-Control'), 'no-store');
    assert.equal(r1.headers.get('X-Cache'), 'BYPASS');
    assert.equal(upstreamCalls, 1);

    // Next read 1s later still probes upstream (503 was not cached)
    clock += 1_000;
    const r2 = await worker.fetch(new Request('https://status.settliq.xyz/api/status'), env);
    assert.equal(r2.status, 503);
    assert.equal(upstreamCalls, 2);

    // Upstream recovers -> fresh 200 is cached and subsequent read hits cache
    healthy = true;
    clock += 1_000;
    const r3 = await worker.fetch(new Request('https://status.settliq.xyz/api/status'), env);
    assert.equal(r3.status, 200);
    assert.equal(r3.headers.get('X-Cache'), 'MISS');
    assert.deepEqual(await r3.json(), { status: 'ok', recoveredAt: 3 });
    assert.equal(upstreamCalls, 3);

    clock += 5_000;
    const r4 = await worker.fetch(new Request('https://status.settliq.xyz/api/status'), env);
    assert.equal(r4.status, 200);
    assert.equal(r4.headers.get('X-Cache'), 'HIT');
    assert.deepEqual(await r4.json(), { status: 'ok', recoveredAt: 3 });
    assert.equal(upstreamCalls, 3);
  } finally {
    globalThis.caches = originalCaches;
    globalThis.fetch = originalFetch;
  }
});

test('network errors clear stale cache and return 503 no-store', async () => {
  let clock = 1_700_000_000_000;
  let shouldThrow = false;

  const originalCaches = globalThis.caches;
  const originalFetch = globalThis.fetch;

  globalThis.caches = { default: createMockCache(() => clock) };
  globalThis.fetch = async () => {
    if (shouldThrow) {
      throw new Error('connect ECONNREFUSED');
    }
    return new Response(JSON.stringify({ status: 'ok' }), {
      status: 200,
      headers: { 'Content-Type': 'application/json' },
    });
  };

  try {
    const env = { API_ORIGIN: 'https://stub.internal' };
    shouldThrow = true;

    const r1 = await worker.fetch(new Request('https://status.settliq.xyz/api/status'), env);
    assert.equal(r1.status, 503);
    assert.equal(r1.headers.get('Cache-Control'), 'no-store');
    assert.equal(r1.headers.get('X-Cache'), 'BYPASS');
    const body = await r1.json();
    assert.equal(body.status, 'down');
    assert.equal(body.error, 'API unreachable');

    // Next request probes upstream again when network recovers
    shouldThrow = false;
    const r2 = await worker.fetch(new Request('https://status.settliq.xyz/api/status'), env);
    assert.equal(r2.status, 200);
    assert.equal(r2.headers.get('X-Cache'), 'MISS');
  } finally {
    globalThis.caches = originalCaches;
    globalThis.fetch = originalFetch;
  }
});
