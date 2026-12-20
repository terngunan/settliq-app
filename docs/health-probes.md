# Health Probes

The backend exposes two probes with separate meanings. Deployments must use
them for different decisions.

| Probe | Endpoint | Question it answers | Checks dependencies | Success | Failure |
|-------|----------|---------------------|---------------------|---------|---------|
| Liveness | `GET /api/v1/health` | Is the process running and answering HTTP? | No | `200 {"status":"ok"}` | No response / connection refused |
| Readiness | `GET /api/v1/health/ready` | Should this instance receive traffic? | Database only, bounded | `200 {"status":"ready"}` | `503 {"status":"not_ready"}` |
| Detailed report | `GET /api/v1/health/admin` | What is the state of each component? | Database and Stellar Horizon | `200` if all healthy, else `503` | `503` if degraded or down |

## Usage rules

- **Liveness decides restarts.** Restart the process only when liveness fails.
  Liveness never checks dependencies, so a database or Horizon outage must not
  cause restarts.
- **Readiness decides traffic.** Remove an instance from load balancing when
  readiness returns `503`. Do not restart it for that reason.
- **Only the database gates readiness.** Requests cannot be served without it.
  Stellar Horizon is external. If it is down, the instance can still serve
  most traffic, so it is visible in `/health/admin` but does not fail readiness.
- **Checks are bounded.** The database check in readiness must finish within
  `HEALTH_READINESS_TIMEOUT_MS` (default `2000`). A slower check counts as down.
- **Do not use the detailed report as a probe.** It calls Horizon with a
  timeout of `STELLAR_HEALTH_TIMEOUT_MS` (default `5000`) and can take
  several seconds.

## Status worker upstream validation

The status page worker (`monitoring/statuspage/worker.js`) proxies the upstream
health report. It validates the upstream response before forwarding it:

- The upstream body must be JSON with a recognized health envelope
  (`status` of `ok`, `ready`, `not_ready`, `degraded`, or `down`, plus the
  expected component fields).
- A malformed upstream response — including a `200` with HTML or non-JSON
  content, or valid JSON with an unrelated shape — is normalized to
  `502 Bad Gateway` with a bounded public payload
  (`{"status":"down","error":"invalid_upstream_response"}`). Raw upstream
  content is never forwarded to clients.
- A valid upstream `503` health report is preserved as `503` with its
  normalized, bounded payload.

## Deployment guidance

- Liveness probe: `GET /api/v1/health`, with a generous failure threshold.
- Readiness probe: `GET /api/v1/health/ready`, with a short period and timeout
  (for example, a 3s timeout and a 2-failure threshold).
- The `docker-compose.yml` healthcheck currently uses `/api/v1/health`, which
  is a liveness check.
