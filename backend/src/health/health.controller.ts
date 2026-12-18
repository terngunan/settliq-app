import { Controller, Get, HttpStatus, Res } from '@nestjs/common';
import { ApiTags, ApiOperation, ApiResponse } from '@nestjs/swagger';
import { Response } from 'express';
import { HealthService, HealthReport } from './health.service';

@ApiTags('health')
@Controller('health')
export class HealthController {
  constructor(private readonly healthService: HealthService) {}

  /**
   * Liveness: the process is running and able to answer HTTP.
   * Never checks dependencies, so a database outage must not restart the process.
   */
  @Get()
  @ApiOperation({ summary: 'Liveness probe (process only, no dependency checks)' })
  @ApiResponse({ status: 200, description: 'Process is alive' })
  rootHealth(): { status: string } {
    return { status: 'ok' };
  }

  /**
   * Readiness: the instance should receive traffic. Returns 503 when a required
   * dependency (the database) is unavailable. See HealthService.checkReadiness.
   */
  @Get('ready')
  @ApiOperation({ summary: 'Readiness probe (traffic eligibility, bounded dependency checks)' })
  @ApiResponse({ status: 200, description: 'Ready to receive traffic' })
  @ApiResponse({ status: 503, description: 'Not ready: a required dependency is unavailable' })
  async readiness(@Res() res: Response): Promise<void> {
    const { ready, database } = await this.healthService.checkReadiness();
    res.status(ready ? HttpStatus.OK : HttpStatus.SERVICE_UNAVAILABLE).json({
      status: ready ? 'ready' : 'not_ready',
      components: { database },
    });
  }

  @Get('admin')
  @ApiOperation({ summary: 'Detailed health report' })
  @ApiResponse({ status: 200, description: 'All components healthy' })
  @ApiResponse({ status: 503, description: 'One or more components degraded or down' })
  async adminHealth(@Res() res: Response): Promise<void> {
    const report: HealthReport = await this.healthService.check();
    const statusCode =
      report.status === 'healthy'
        ? HttpStatus.OK
        : HttpStatus.SERVICE_UNAVAILABLE;
    res.status(statusCode).json(report);
  }
}
