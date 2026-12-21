// Tests for the status page worker's upstream payload validation.
// Run with a local Worker harness (e.g. `wrangler dev` + fetch) or a browser
// harness that stubs `fetch`; no live network deployment is required.

import { describe, it, expect, vi, beforeEach, afterEach } from 'vitest';
import worker from './worker.js';

const UPSTREAM = 'https://upstream.example/health';

function makeEnv(upstreamResponse) {
  return {
    UPSTREAM_URL: UPSTREAM,
    ASSETS: {
      fetch: vi.fn(async () => new Response('asset', { status: 200 })),
    },
    __fetch: upstreamResponse,
  };
}

function stubFetch(handler) {
  const original = globalThis.fetch;
  globalThis.fetch = vi.fn(handler);
  return () => {
    globalThis.fetch = original;
  };
}

async function callWorker(env, request = new Request('https://status.example/')) {
  return worker.fetch(request, env, {});
}

describe('status worker upstream validation', () => {
  let restoreFetch;

  beforeEach(() => {
    restoreFetch = null;
  });

  afterEach(() => {
    if (restoreFetch) restoreFetch();
    vi.restoreAllMocks();
  });

  it('normalizes a 200 HTML upstream response to a gateway error', async () => {
    restoreFetch = stubFetch(async () =>
      new Response('<!doctype html><html><body>oops</body></html>', {
        status: 200,
        headers: { 'content-type': 'text/html' },
      })
    );

    const res = await callWorker(makeEnv());

    expect(res.status).toBe(502);
    const body = await res.json();
    expect(body).toMatchObject({ status: 'error' });
    expect(JSON.stringify(body)).not.toContain('oops');
  });

  it('rejects valid JSON with an unrelated shape', async () => {
    restoreFetch = stubFetch(async () =>
      new Response(JSON.stringify({ hello: 'world', nested: { a: 1 } }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    );

    const res = await callWorker(makeEnv());

    expect(res.status).toBe(502);
    const body = await res.json();
    expect(body).toMatchObject({ status: 'error' });
    expect(JSON.stringify(body)).not.toContain('hello');
  });

  it('preserves a valid upstream 503 health report', async () => {
    const report = {
      status: 'degraded',
      services: [{ name: 'api', status: 'down' }],
      updatedAt: '2024-01-01T00:00:00.000Z',
    };
    restoreFetch = stubFetch(async () =>
      new Response(JSON.stringify(report), {
        status: 503,
        headers: { 'content-type': 'application/json' },
      })
    );

    const res = await callWorker(makeEnv());

    expect(res.status).toBe(503);
    const body = await res.json();
    expect(body).toMatchObject({ status: 'degraded' });
    expect(Array.isArray(body.services)).toBe(true);
  });

  it('bounds the public payload for oversized upstream reports', async () => {
    const huge = {
      status: 'ok',
      services: Array.from({ length: 500 }, (_, i) => ({
        name: `svc-${i}`,
        status: 'up',
        detail: 'x'.repeat(200),
      })),
    };
    restoreFetch = stubFetch(async () =>
      new Response(JSON.stringify(huge), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      })
    );

    const res = await callWorker(makeEnv());
    const text = await res.text();

    expect(text.length).toBeLessThan(64 * 1024);
  });
});
