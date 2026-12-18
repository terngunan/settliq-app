import { BadRequestException, Injectable, NotFoundException } from '@nestjs/common';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository, Between, FindOptionsWhere } from 'typeorm';
import { isISO31661Alpha2 } from 'class-validator';
import { WaitlistEntry } from './entities/waitlist.entity';
import { JoinWaitlistDto } from './dto/join-waitlist.dto';

const REFERRAL_CODE_MAX_ATTEMPTS: number = 5;

// RFC 4180: quote fields containing commas, double quotes, CR or LF; double embedded quotes.
function escapeCsvField(value: string | number | null | undefined): string {
  const text = value == null ? '' : String(value);
  return /[",\r\n]/.test(text) ? `"${text.replace(/"/g, '""')}"` : text;
}

export interface ExportCsvOptions {
  dateFrom?: string;
  dateTo?: string;
  country?: string;
  includeUnsubscribed?: boolean;
}

@Injectable()
export class WaitlistService {
  constructor(
    @InjectRepository(WaitlistEntry)
    private readonly waitlistRepo: Repository<WaitlistEntry>,
  ) {}

  async join(dto: JoinWaitlistDto): Promise<WaitlistEntry> {
    const existing = await this.waitlistRepo.findOne({
      where: [{ email: dto.email }, { username: dto.username }],
    });
    if (existing) {
      return existing;
    }

    const referralCode = await this.generateUniqueReferralCode();

    const entry = this.waitlistRepo.create({
      email: dto.email,
      username: dto.username,
      businessName: dto.businessName,
      country: dto.country,
      referralCode,
      unsubscribeToken: randomBytes(16).toString('hex'),
    });

    return this.waitlistRepo.save(entry);
  }

  async findByEmail(email: string): Promise<WaitlistEntry | null> {
    return this.waitlistRepo.findOne({ where: { email } });
  }

  async unsubscribe(token: string): Promise<void> {
    const entry = await this.waitlistRepo.findOne({
      where: { unsubscribeToken: token },
    });
    if (!entry) {
      throw new NotFoundException('Invalid unsubscribe token');
    }
    entry.unsubscribed = true;
    await this.waitlistRepo.save(entry);
  }

  async getPosition(id: string): Promise<number> {
    const entry = await this.waitlistRepo.findOne({ where: { id } });
    if (!entry) {
      throw new NotFoundException('Waitlist entry not found');
    }
    // Row-value comparison on (createdAt, id) is lexicographic: entries with an
    // identical timestamp are ordered by the immutable uuid. Comparing in SQL
    // avoids JS Date round-tripping, which truncates Postgres microseconds.
    const ahead = await this.waitlistRepo
      .createQueryBuilder('waitlist')
      .where(
        '("waitlist"."createdAt", "waitlist"."id") < (SELECT "e"."createdAt", "e"."id" FROM "waitlist_entries" "e" WHERE "e"."id" = :id)',
        { id: entry.id },
      )
      .getCount();
    return ahead + 1;
  }

  async exportCsv(options: ExportCsvOptions = {}): Promise<string> {
    const where: FindOptionsWhere<WaitlistEntry> = {};

    const dateFrom = options.dateFrom ? new Date(options.dateFrom) : undefined;
    const dateTo = options.dateTo ? this.toInclusiveUpperBound(options.dateTo) : undefined;

    if (dateFrom && dateTo) {
      where.createdAt = Between(dateFrom, dateTo);
    } else if (dateFrom) {
      where.createdAt = Between(dateFrom, new Date());
    } else if (dateTo) {
      where.createdAt = Between(new Date(0), dateTo);
    }

    if (options.country) {
      const country = options.country.trim().toUpperCase();
      if (!isISO31661Alpha2(country)) {
        throw new BadRequestException('country must be an ISO 3166-1 alpha-2 code');
      }
      where.country = country;
    }

    if (!options.includeUnsubscribed) {
      where.unsubscribed = false;
    }

    const entries = await this.waitlistRepo.find({
      where,
      order: { createdAt: 'ASC', id: 'ASC' },
    });

    const header = 'email,username,businessName,country,referrals,createdAt';
    const rows = entries.map((e) =>
      [
        e.email,
        e.username,
        e.businessName ?? '',
        e.country ?? '',
        e.referrals,
        e.createdAt.toISOString(),
      ]
        .map(escapeCsvField)
        .join(','),
    );

    return [header, ...rows].join('\n');
  }

  /** A date-only upper bound (YYYY-MM-DD) includes the whole UTC day. */
  private toInclusiveUpperBound(value: string): Date {
    const date = new Date(value);
    if (/^\d{4}-\d{2}-\d{2}$/.test(value)) {
      return new Date(date.getTime() + 24 * 60 * 60 * 1000 - 1);
    }
    return date;
  }

  private generateReferralCode(): string {
    return Math.random().toString(36).substring(2, 10).toUpperCase();
  }

  private generateUnsubscribeToken(): string {
    return Math.random().toString(36).substring(2) + Date.now().toString(36);
  }
}
