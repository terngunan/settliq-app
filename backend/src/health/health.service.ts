import { Injectable, Logger } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { InjectDataSource } from '@nestjs/typeorm';
import { DataSource } from 'typeorm';

export type ComponentHealthCode =
  | 'DATABASE_UNREACHABLE'
  | 'STELLAR_UNHEALTHY'
  | 'STELLAR_UNREACHABLE';

export interface ComponentHealth {
  status: 'healthy' | 'degraded' | 'down';
  latency: number;
  code?: ComponentHealthCode;
}

export interface HealthReport {
  status: 'healthy' | 'degraded' | 'down';
  timestamp: string;
  components: {
    database: ComponentHealth;
    stellar: ComponentHealth;
  };
}

@Injectable()
export class HealthService {
  private readonly logger = new Logger(HealthService.name);

  constructor(
    @InjectDataSource() private readonly dataSource: DataSource,
    private readonly config: ConfigService,
  ) {}

  async check(): Promise<HealthReport> {
    const [database, stellar] = await Promise.all([
      this.checkDatabase(),
      this.checkStellar(),
    ]);

    const statuses = [database.status, stellar.status];
    let status: HealthReport['status'] = 'healthy';
    if (statuses.includes('down')) {
      status = 'down';
    } else if (statuses.includes('degraded')) {
      status = 'degraded';
    }

    return {
      status,
      timestamp: new Date().toISOString(),
      components: { database, stellar },
    };
  }

  async checkDatabase(): Promise<ComponentHealth> {
    const start = Date.now();
    try {
      await this.dataSource.query('SELECT 1');
      return { status: 'healthy', latency: Date.now() - start };
    } catch (err) {
      this.logger.error(
        `Database health check failed: ${err instanceof Error ? err.message : String(err)}`,
        err instanceof Error ? err.stack : undefined,
      );
      return {
        status: 'down',
        latency: Date.now() - start,
        code: 'DATABASE_UNREACHABLE',
      };
    }
  }

  async checkStellar(): Promise<ComponentHealth> {
    const start = Date.now();
    const horizonUrl =
      this.config.get<string>('STELLAR_HORIZON_URL') ?? 'https://horizon.stellar.org';
    const timeoutMs = this.config.get<number>('STELLAR_HEALTH_TIMEOUT_MS', 5000);

    try {
      const res = await fetch(`${horizonUrl}`, {
        signal: AbortSignal.timeout(timeoutMs),
        headers: { Accept: 'application/json' },
      });

      if (!res.ok) {
        this.logger.warn(`Stellar Horizon responded with status ${res.status}`);
        return {
          status: 'degraded',
          latency: Date.now() - start,
          code: 'STELLAR_UNHEALTHY',
        };
      }

      return { status: 'healthy', latency: Date.now() - start };
    } catch (err) {
      this.logger.error(
        `Stellar Horizon health check failed: ${err instanceof Error ? err.message : String(err)}`,
        err instanceof Error ? err.stack : undefined,
      );
      return {
        status: 'down',
        latency: Date.now() - start,
        code: 'STELLAR_UNREACHABLE',
      };
    }
  }
}
