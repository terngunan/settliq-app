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
    const timeoutMs = this.config.get<number>('DB_HEALTH_TIMEOUT_MS', 3000);
    let timer: NodeJS.Timeout | undefined;

    try {
      // Bounds pool acquisition and query execution together.
      await Promise.race([
        this.dataSource.query('SELECT 1'),
        new Promise<never>((_, reject) => {
          timer = setTimeout(
            () => reject(new Error(`Database probe timed out after ${timeoutMs}ms`)),
            timeoutMs,
          );
        }),
      ]);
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
    } finally {
      clearTimeout(timer);
    }
  }

  async checkStellar(): Promise<ComponentHealth> {
    const start = Date.now();
    const horizonUrl =
      this.config.get<string>('STELLAR_HORIZON_URL') ?? 'https://horizon.stellar.org';
    const timeoutMs = this.parseTimeoutMs(
      this.config.get<number | string>('STELLAR_HEALTH_TIMEOUT_MS', 5000),
    );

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

      let body: unknown;
      try {
        body = await res.json();
      } catch {
        return {
          status: 'degraded',
          latency: Date.now() - start,
          message: 'Horizon responded with invalid JSON',
        };
      }

      if (!this.isHorizonRoot(body)) {
        return {
          status: 'degraded',
          latency: Date.now() - start,
          message: 'Response is not a Horizon root document',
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

  private isHorizonRoot(body: unknown): boolean {
    return (
      typeof body === 'object' &&
      body !== null &&
      typeof (body as Record<string, unknown>).horizon_version === 'string'
    );
  }

  /**
   * Environment values arrive as strings. Accept only positive integers
   * (milliseconds); blank, negative, fractional or non-numeric values fall
   * back to the default timeout.
   */
  private parseTimeoutMs(value: number | string | undefined): number {
    const DEFAULT_TIMEOUT_MS = 5000;
    // Number('') and Number('  ') are 0, so blank values fall through to the default.
    const parsed = Number(value);
    return Number.isInteger(parsed) && parsed > 0 ? parsed : DEFAULT_TIMEOUT_MS;
  }
}
