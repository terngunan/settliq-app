import { Injectable } from '@nestjs/common';

export const DEFAULT_HTTP_DURATION_BUCKETS = [
  0.005, 0.01, 0.025, 0.05, 0.1, 0.25, 0.5, 1, 2.5, 5, 10,
] as const;

interface RouteHistogram {
  bucketCounts: number[];
  sum: number;
  count: number;
}

export interface RouteRequestLike {
  baseUrl?: string;
  route?: { path?: unknown };
}

function escapeLabelValue(value: string): string {
  return value.replace(/\\/g, '\\\\').replace(/"/g, '\\"').replace(/\n/g, '\\n');
}

/**
 * Tracks HTTP request latency in a Prometheus histogram (`http_request_duration_seconds`)
 * labeled by normalized route template (`route`), matching `grafana/dashboards/api-latency.json`.
 */
@Injectable()
export class MetricsService {
  private readonly buckets: readonly number[] = DEFAULT_HTTP_DURATION_BUCKETS;
  private readonly histograms = new Map<string, RouteHistogram>();

  /**
   * Normalizes an Express/Nest request into a bounded route template label
   * so path parameters (e.g. `/api/v1/merchants/:id`) do not explode cardinality.
   */
  normalizeRoute(req: RouteRequestLike): string {
    const routePath = typeof req.route?.path === 'string' ? req.route.path : '';
    const baseUrl = typeof req.baseUrl === 'string' ? req.baseUrl : '';

    if (!routePath) {
      return 'unmatched';
    }

    const combined = `${baseUrl}${routePath}`.replace(/\/+/g, '/');
    if (combined.length > 1 && combined.endsWith('/')) {
      return combined.slice(0, -1);
    }
    return combined || '/';
  }

  /**
   * Records a single HTTP request duration observation (in seconds) for a route template.
   */
  observeHttpRequestDuration(route: string, durationSeconds: number): void {
    const safeDuration = Number.isFinite(durationSeconds) && durationSeconds >= 0 ? durationSeconds : 0;
    let entry = this.histograms.get(route);
    if (!entry) {
      entry = {
        bucketCounts: new Array<number>(this.buckets.length).fill(0),
        sum: 0,
        count: 0,
      };
      this.histograms.set(route, entry);
    }

    for (let i = 0; i < this.buckets.length; i += 1) {
      if (safeDuration <= this.buckets[i]) {
        entry.bucketCounts[i] += 1;
      }
    }
    entry.sum += safeDuration;
    entry.count += 1;
  }

  /**
   * Renders all collected metrics in Prometheus text exposition format (0.0.4).
   */
  renderPrometheusMetrics(): string {
    const lines: string[] = [
      '# HELP http_request_duration_seconds HTTP request duration in seconds',
      '# TYPE http_request_duration_seconds histogram',
    ];

    const sortedRoutes = Array.from(this.histograms.keys()).sort();
    for (const route of sortedRoutes) {
      const entry = this.histograms.get(route)!;
      const escapedRoute = escapeLabelValue(route);

      for (let i = 0; i < this.buckets.length; i += 1) {
        lines.push(
          `http_request_duration_seconds_bucket{route="${escapedRoute}",le="${this.buckets[i]}"} ${entry.bucketCounts[i]}`,
        );
      }
      lines.push(
        `http_request_duration_seconds_bucket{route="${escapedRoute}",le="+Inf"} ${entry.count}`,
      );
      lines.push(`http_request_duration_seconds_sum{route="${escapedRoute}"} ${entry.sum}`);
      lines.push(`http_request_duration_seconds_count{route="${escapedRoute}"} ${entry.count}`);
    }

    return `${lines.join('\n')}\n`;
  }
}
