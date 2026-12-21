import { Injectable, NestMiddleware } from '@nestjs/common';
import { NextFunction, Request, Response } from 'express';
import { MetricsService } from './metrics.service';

/**
 * Measures HTTP request latency and records observations into `MetricsService`.
 */
@Injectable()
export class HttpMetricsMiddleware implements NestMiddleware {
  constructor(private readonly metricsService: MetricsService) {}

  use(req: Request, res: Response, next: NextFunction): void {
    const startNs = process.hrtime.bigint();

    res.on('finish', () => {
      const route = this.metricsService.normalizeRoute(req);
      if (route === '/metrics') {
        return;
      }
      const elapsedNs = process.hrtime.bigint() - startNs;
      const durationSeconds = Number(elapsedNs) / 1e9;
      this.metricsService.observeHttpRequestDuration(route, durationSeconds);
    });

    next();
  }
}
