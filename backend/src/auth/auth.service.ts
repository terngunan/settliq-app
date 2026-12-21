import {
  Injectable,
  UnauthorizedException,
  ConflictException,
  NotFoundException,
  BadRequestException,
} from '@nestjs/common';
import { JwtService } from '@nestjs/jwt';
import { InjectRepository } from '@nestjs/typeorm';
import { DataSource, Repository } from 'typeorm';
import * as bcrypt from 'bcrypt';
import * as crypto from 'crypto';
import { Merchant, MerchantStatus } from '../merchants/entities/merchant.entity';
import { RefreshToken } from './refresh-token.entity';
import { RegisterDto } from './dto/register.dto';
import { LoginDto } from './dto/login.dto';
import { AuthTokenResponseDto } from './dto/auth-token-response.dto';

/** Lifetime of a refresh token: 30 days. */
const REFRESH_TOKEN_TTL_MS = 30 * 24 * 60 * 60 * 1000;

/** Number of random bytes in a generated API key (256 bits of entropy). */
const API_KEY_BYTES = 32;

/** Prefix applied to generated API keys for easy identification. */
const API_KEY_PREFIX = 'sk_live_';

/** Lifetime of a password reset token: 1 hour. */
const PASSWORD_RESET_TTL_MS = 60 * 60 * 1000;

/** PostgreSQL unique_violation error code. */
const PG_UNIQUE_VIOLATION = '23505';

/**
 * Maximum number of expired refresh-token rows removed per cleanup batch.
 * Bounded so a maintenance run never holds long locks or a huge transaction.
 */
const REFRESH_TOKEN_CLEANUP_BATCH_SIZE = 500;

/**
 * Operating cadence for refresh-token expiry cleanup: run hourly (e.g. via a
 * scheduled job or cron entry invoking `cleanupExpiredRefreshTokens`).
 * Expired rows are removed in bounded batches until none remain, so abandoned
 * sessions do not accumulate indefinitely while valid sessions stay usable.
 */
const REFRESH_TOKEN_CLEANUP_CADENCE = 'hourly';

/** Result of generating or rotating an API key. The plaintext key is only returned once. */
export interface GeneratedApiKey {
  apiKey: string;
  createdAt: Date;
}

@Injectable()
export class AuthService {
  constructor(
    @InjectRepository(Merchant)
    private readonly merchantsRepo: Repository<Merchant>,
    @InjectRepository(RefreshToken)
    private readonly refreshTokenRepo: Repository<RefreshToken>,
    private readonly jwtService: JwtService,
    private readonly dataSource: DataSource,
  ) {}

  /**
   * Remove expired refresh-token rows in bounded batches.
   *
   * Intended to run on the documented cadence (see
   * REFRESH_TOKEN_CLEANUP_CADENCE) so sessions abandoned by clients do not
   * leave rows behind indefinitely. Only rows whose `expiresAt` is in the past
   * are deleted; valid sessions are untouched and remain usable. Returns the
   * total number of rows removed.
   */
  async cleanupExpiredRefreshTokens(
    batchSize: number = REFRESH_TOKEN_CLEANUP_BATCH_SIZE,
  ): Promise<number> {
    const size = Math.max(1, Math.floor(batchSize));
    let totalRemoved = 0;

    // Loop until a batch removes fewer rows than requested, meaning no expired
    // rows remain. Each iteration is a bounded DELETE so locks stay short.
    for (;;) {
      const expiredIds = await this.refreshTokenRepo
        .createQueryBuilder('rt')
        .select('rt.id', 'id')
        .where('rt.expiresAt < :now', { now: new Date() })
        .orderBy('rt.expiresAt', 'ASC')
        .limit(size)
        .getRawMany<{ id: string }>();

      if (expiredIds.length === 0) break;

      const ids = expiredIds.map((row) => row.id);
      const result = await this.refreshTokenRepo
        .createQueryBuilder()
        .delete()
        .from(RefreshToken)
        .whereInIds(ids)
        .execute();

      totalRemoved += result.affected ?? 0;

      if (expiredIds.length < size) break;
    }

    return totalRemoved;
  }

  async register(dto: RegisterDto): Promise<AuthTokenResponseDto> {
    const existing = await this.merchantsRepo.findOne({ where: { email: dto.email } });
    if (existing) throw new ConflictException('Email already registered');

    const passwordHash = await bcrypt.hash(dto.password, 12);

    // Persist the merchant and its initial refresh credential within a single
    // transaction so a session persistence failure rolls back the merchant
    // creation. This keeps registration atomic: the email is never claimed
    // without a usable session, and a retry after a transient failure will
    // not hit a duplicate-merchant conflict.
    let merchant: Merchant;
    let rawRefreshToken: string;
    try {
      const result = await this.dataSource.transaction(async (manager) => {
        const merchantsRepo = manager.getRepository(Merchant);
        const refreshTokenRepo = manager.getRepository(RefreshToken);

        const merchant = merchantsRepo.create({
          email: dto.email,
          passwordHash,
          name: dto.name,
          status: MerchantStatus.PENDING,
        });
        const saved = await merchantsRepo.save(merchant);

        const rawRefreshToken = crypto.randomBytes(32).toString('hex');
        const refreshToken = refreshTokenRepo.create({
          tokenHash: this.hashToken(rawRefreshToken),
          merchant: saved,
          expiresAt: new Date(Date.now() + REFRESH_TOKEN_TTL_MS),
        });
        await refreshTokenRepo.save(refreshToken);

        return { merchant: saved, rawRefreshToken };
      });
      merchant = result.merchant;
      rawRefreshToken = result.rawRefreshToken;
    } catch (error) {
      if (this.isEmailUniqueViolation(error)) {
        throw new ConflictException('Email already registered');
      }
      throw error;
    }

    return this.buildTokenResponse(merchant, rawRefreshToken);
  }

  /**
   * Returns true when the error is a PostgreSQL unique violation on the
   * merchant email constraint. Unrelated database errors return false so
   * they propagate unchanged.
   */
  private isEmailUniqueViolation(error: unknown): boolean {
    if (!error || typeof error !== 'object') return false;
    const err = error as {
      code?: string;
      constraint?: string;
      driverError?: { code?: string; constraint?: string };
    };
    const code = err.code ?? err.driverError?.code;
    if (code !== PG_UNIQUE_VIOLATION) return false;
    const constraint = err.constraint ?? err.driverError?.constraint;
    if (!constraint) return true;
    return constraint.toLowerCase().includes('email');
  }

  async login(dto: LoginDto): Promise<AuthTokenResponseDto> {
    const merchant = await this.merchantsRepo.findOne({ where: { email: dto.email } });
    if (!merchant) throw new UnauthorizedException('Invalid credentials');

    const valid = await bcrypt.compare(dto.password, merchant.passwordHash);
    if (!valid) throw new UnauthorizedException('Invalid credentials');

    if (merchant.status !== MerchantStatus.ACTIVE) {
      throw new UnauthorizedException('Merchant account is suspended or pending approval');
    }

    return this.issueTokenPair(merchant);
  }

  /**
   * Begin the password reset flow.
   *
   * Generates a cryptographically random, time-limited reset token and persists
   * it on the merchant. To avoid account enumeration, an unknown email is a
   * silent no-op. The plaintext token is returned so the caller (email sender)
   * can deliver it; it is never stored in plaintext.
   */
  async forgotPassword(email: string): Promise<{ resetToken: string | null }> {
    const merchant = await this.merchantsRepo.findOne({ where: { email } });
    if (!merchant) {
      return { resetToken: null };
    }

    const resetToken = crypto.randomBytes(32).toString('hex');
    merchant.passwordResetToken = this.hashToken(resetToken);
    merchant.passwordResetExpiry = new Date(Date.now() + PASSWORD_RESET_TTL_MS);
    await this.merchantsRepo.save(merchant);

    return { resetToken };
  }

  /**
   * Complete the password reset flow.
   *
   * Validates the reset token against the stored hash, rejects missing/expired
   * tokens with 400 Bad Request, hashes the new password with bcrypt, and
   * clears the reset token and expiry so it cannot be reused.
   *
   * The password hash update and token invalidation are performed in a single
   * atomic conditional UPDATE keyed on the stored token hash. Concurrent
   * requests presenting the same token race on that row: only the first to
   * execute the UPDATE matches the token, and every subsequent request sees
   * zero affected rows and is rejected — preventing replay.
   */
  async resetPassword(resetToken: string, newPassword: string): Promise<void> {
    const tokenHash = this.hashToken(resetToken);

    const merchant = await this.merchantsRepo.findOne({
      where: { passwordResetToken: tokenHash },
    });

    if (!merchant) {
      throw new BadRequestException('Invalid or expired password reset token');
    }

    if (!merchant.passwordResetExpiry || merchant.passwordResetExpiry < new Date()) {
      throw new BadRequestException('Invalid or expired password reset token');
    }

    const passwordHash = await bcrypt.hash(newPassword, 12);

    // Atomic consume and session revocation in one transaction: only apply the
    // new hash and clear the token when the stored token still matches, then
    // revoke every refresh token for the merchant. A concurrent request that
    // already consumed the token will match zero rows and roll back.
    await this.merchantsRepo.manager.transaction(async (manager) => {
      const result = await manager
        .createQueryBuilder()
        .update(Merchant)
        .set({
          passwordHash,
          passwordResetToken: null,
          passwordResetExpiry: null,
        })
        .where('id = :id', { id: merchant.id })
        .andWhere('passwordResetToken = :tokenHash', { tokenHash })
        .execute();

      if (!result.affected) {
        throw new BadRequestException('Invalid or expired password reset token');
      }

      await manager.delete(RefreshToken, { merchantId: merchant.id });
    });
  }

  /**
   * Rotate a refresh token.
   *
   * Flow:
   *  1. SHA-256 hash the incoming opaque token.
   *  2. Look up the stored record by hash.
   

/* … truncated 2688 chars — edit only what you need near the top … */
