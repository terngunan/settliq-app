import { Controller, Get, MiddlewareConsumer, Module, NestModule, Param } from '@nestjs/common';
import { Test } from '@nestjs/testing';
import * as request from 'supertest';
import { HttpMetricsMiddleware } from './http-metrics.middleware';
import { MetricsModule } from './metrics.module';
import { DEFAULT_HTTP_DURATION_BUCKETS, MetricsService } from './metrics.service';

@Controller()
class FixtureRoutesController {
  @Get('health')
  getHealth(): { ok: boolean } {
    return { ok: true };
  }

  @Get('payments/:id')
  getPayment(@Param('id') id: string): { id: string } {
    return { id };
  }
}

@Module({
  imports: [MetricsModule],
  controllers: [FixtureRoutesController],
})
class FixtureAppModule implements NestModule {
  configure(consumer: MiddlewareConsumer): void {
    consumer.apply(HttpMetricsMiddleware).forRoutes('*');
  }
}

describe('MetricsService', () => {
  it('normalizes matched route templates and unmatched requests', () => {
    const service = new MetricsService();

    expect(service.normalizeRoute({ baseUrl: '/api/v1', route: { path: '/health' } })).toBe(
      '/api/v1/health',
    );
    expect(service.normalizeRoute({ baseUrl: '/api/v1', route: { path: '/payments/:id/' } })).toBe(
      '/api/v1/payments/:id',
    );
    expect(service.normalizeRoute({ baseUrl: '', route: undefined })).toBe('unmatched');
  });

  it('renders cumulative Prometheus histogram buckets, sum, and count', () => {
    const service = new MetricsService();
    service.observeHttpRequestDuration('/api/v1/health', 0.02);
    service.observeHttpRequestDuration('/api/v1/health', 0.4);

    const output = service.renderPrometheusMetrics();
    expect(output).toContain('# HELP http_request_duration_seconds HTTP request duration in seconds');
    expect(output).toContain('# TYPE http_request_duration_seconds histogram');

    for (const bucket of DEFAULT_HTTP_DURATION_BUCKETS) {
      expect(output).toContain(
        `http_request_duration_seconds_bucket{route="/api/v1/health",le="${bucket}"}`,
      );
    }

    expect(output).toContain('http_request_duration_seconds_bucket{route="/api/v1/health",le="0.01"} 0');
    expect(output).toContain('http_request_duration_seconds_bucket{route="/api/v1/health",le="0.025"} 1');
    expect(output).toContain('http_request_duration_seconds_bucket{route="/api/v1/health",le="0.5"} 2');
    expect(output).toContain('http_request_duration_seconds_bucket{route="/api/v1/health",le="+Inf"} 2');
    expect(output).toContain('http_request_duration_seconds_count{route="/api/v1/health"} 2');
  });
});

describe('HTTP Latency Metrics (disposable NestJS fixture)', () => {
  it('emits histogram observations for two route templates and collapses dynamic IDs', async () => {
    const moduleRef = await Test.createTestingModule({
      imports: [FixtureAppModule],
    }).compile();

    const app = moduleRef.createNestApplication();
    app.setGlobalPrefix('api/v1', { exclude: ['metrics'] });
    await app.init();

    try {
      await request(app.getHttpServer()).get('/api/v1/health').expect(200);
      await request(app.getHttpServer()).get('/api/v1/payments/pay_123').expect(200);
      await request(app.getHttpServer()).get('/api/v1/payments/pay_456').expect(200);
      await request(app.getHttpServer()).get('/api/v1/does-not-exist').expect(404);

      const metricsRes = await request(app.getHttpServer()).get('/metrics').expect(200);
      expect(metricsRes.headers['content-type']).toContain('text/plain');

      const body = metricsRes.text;
      expect(body).toContain('http_request_duration_seconds_count{route="/api/v1/health"} 1');
      expect(body).toContain('http_request_duration_seconds_count{route="/api/v1/payments/:id"} 2');
      expect(body).toContain('http_request_duration_seconds_count{route="unmatched"} 1');
      expect(body).not.toContain('pay_123');
      expect(body).not.toContain('pay_456');
      expect(body).not.toContain('route="/metrics"');
    } finally {
      await app.close();
    }
  });
});
