import { Injectable } from '@nestjs/common';
import { ConfigService } from '@nestjs/config';
import { InjectDataSource } from '@nestjs/typeorm';
import { DataSource } from 'typeorm';

export interface ComponentHealth {
  status: 'healthy' | 'degraded' | 'down';
  latency: number;
  message?: string;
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

  /**
   * Traffic-eligibility check used by the readiness probe.
   *
   * Policy: only the database is a readiness dependency. A request cannot be
   * served without it. Stellar Horizon is an external service; if it is down,
   * the instance can still serve most traffic, so it is reported by the admin
   * report but does not remove the instance from rotation.
   *
   * The check is bounded by HEALTH_READINESS_TIMEOUT_MS so a hung database
   * connection cannot stall the probe past the orchestrator's timeout.
   */
  async checkReadiness(): Promise<{ ready: boolean; database: ComponentHealth }> {
    const timeoutMs = this.config.get<number>('HEALTH_READINESS_TIMEOUT_MS', 2000);
    let timer: NodeJS.Timeout | undefined;

    const timeout = new Promise<ComponentHealth>((resolve) => {
      timer = setTimeout(
        () =>
          resolve({
            status: 'down',
            latency: timeoutMs,
            message: `Database check exceeded ${timeoutMs}ms`,
          }),
        timeoutMs,
      );
    });

    try {
      const database = await Promise.race([this.checkDatabase(), timeout]);
      return { ready: database.status === 'healthy', database };
    } finally {
      clearTimeout(timer);
    }
  }

  async checkDatabase(): Promise<ComponentHealth> {
    const start = Date.now();
    try {
      await this.dataSource.query('SELECT 1');
      return { status: 'healthy', latency: Date.now() - start };
    } catch (err) {
      return {
        status: 'down',
        latency: Date.now() - start,
        message: err instanceof Error ? err.message : 'Database unreachable',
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
        return {
          status: 'degraded',
          latency: Date.now() - start,
          message: `Horizon responded with status ${res.status}`,
        };
      }

      return { status: 'healthy', latency: Date.now() - start };
    } catch (err) {
      return {
        status: 'down',
        latency: Date.now() - start,
        message: err instanceof Error ? err.message : 'Stellar Horizon unreachable',
      };
    }
  }
}
