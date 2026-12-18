import { BadRequestException, Controller, Get, Logger, Query, Req, Res, UseGuards } from '@nestjs/common';
import {
  ApiTags,
  ApiBearerAuth,
  ApiOperation,
  ApiQuery,
  ApiProduces,
} from '@nestjs/swagger';
import { Request, Response } from 'express';
import { WaitlistService } from '../waitlist/waitlist.service';
import { JwtAuthGuard } from '../auth/guards/jwt.guard';
import { RolesGuard } from '../auth/guards/roles.guard';
import { Roles } from '../auth/decorators/roles.decorator';
import { MerchantRole } from '../merchants/entities/merchant.entity';

const ISO_DATE_ONLY = /^\d{4}-\d{2}-\d{2}$/;
const ISO_DATE_TIME = /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}(:\d{2}(\.\d{1,3})?)?(Z|[+-]\d{2}:\d{2})$/;

function parseBooleanFlag(name: string, value?: string): boolean {
  if (value === undefined) return false;
  if (value === 'true') return true;
  if (value === 'false') return false;
  throw new BadRequestException(`${name} must be "true" or "false"`);
}

function parseIsoDate(name: string, value?: string): Date | undefined {
  if (value === undefined) return undefined;
  const isDateOnly = ISO_DATE_ONLY.test(value);
  if (!isDateOnly && !ISO_DATE_TIME.test(value)) {
    throw new BadRequestException(`${name} must be an ISO 8601 date (YYYY-MM-DD) or date-time`);
  }
  const date = new Date(value);
  // Reject calendar overflow such as 2024-02-30, which Date would silently roll over.
  if (Number.isNaN(date.getTime()) || (isDateOnly && date.toISOString().slice(0, 10) !== value)) {
    throw new BadRequestException(`${name} is not a valid calendar date`);
  }
  return date;
}

@ApiTags('admin / waitlist')
@ApiBearerAuth()
@UseGuards(JwtAuthGuard, RolesGuard)
@Roles(MerchantRole.ADMIN)
@Controller('admin/waitlist')
export class AdminWaitlistController {
  private readonly logger = new Logger(AdminWaitlistController.name);

  constructor(private readonly waitlistService: WaitlistService) {}

  /**
   * GET /api/v1/admin/waitlist/export
   * Downloads a CSV of waitlist members.
   * Unsubscribed members are excluded by default; pass includeUnsubscribed=true to opt in.
   */
  @Get('export')
  @ApiOperation({ summary: 'Export waitlist as CSV' })
  @ApiProduces('text/csv')
  @ApiQuery({ name: 'country', required: false, description: 'Filter by ISO country code' })
  @ApiQuery({
    name: 'dateFrom',
    required: false,
    description:
      'ISO 8601 date (YYYY-MM-DD, start of that UTC day) or date-time. Inclusive lower bound.',
  })
  @ApiQuery({
    name: 'dateTo',
    required: false,
    description:
      'ISO 8601 date (YYYY-MM-DD, the whole UTC day is included) or date-time. Inclusive upper bound. Must not be earlier than dateFrom.',
  })
  @ApiQuery({
    name: 'includeUnsubscribed',
    required: false,
    description: 'Set true to include unsubscribed members. Accepts "true" or "false" only.',
  })
  async exportCsv(
    @Query('country') country?: string,
    @Query('dateFrom') dateFrom?: string,
    @Query('dateTo') dateTo?: string,
    @Query('includeUnsubscribed') includeUnsubscribed?: string,
    @Req() req?: Request,
    @Res({ passthrough: true }) res?: Response,
  ): Promise<string> {
    const from = parseIsoDate('dateFrom', dateFrom);
    const to = parseIsoDate('dateTo', dateTo);
    if (from && to && from.getTime() > to.getTime()) {
      throw new BadRequestException('dateFrom must not be after dateTo');
    }

    const includeUnsubscribedFlag = parseBooleanFlag('includeUnsubscribed', includeUnsubscribed);

    // Audit: record actor, filter summary and outcome only. Never log exported rows or request credentials.
    const audit = {
      event: 'waitlist.export',
      actorId: (req?.user as { merchantId?: string } | undefined)?.merchantId ?? null,
      filters: {
        country: country ?? null,
        dateFrom: dateFrom ?? null,
        dateTo: dateTo ?? null,
        includeUnsubscribed: includeUnsubscribedFlag,
      },
    };

    let csv: string;
    try {
      csv = await this.waitlistService.exportCsv({
        country,
        dateFrom,
        dateTo,
        includeUnsubscribed: includeUnsubscribedFlag,
      });
    } catch (err) {
      this.logger.warn(
        JSON.stringify({
          ...audit,
          outcome: 'failure',
          errorName: err instanceof Error ? err.name : 'UnknownError',
        }),
      );
      throw err;
    }

    this.logger.log(JSON.stringify({ ...audit, outcome: 'success' }));

    res.setHeader('Content-Type', 'text/csv');
    res.setHeader('Content-Disposition', 'attachment; filename="waitlist-export.csv"');

    return csv;
  }
}
