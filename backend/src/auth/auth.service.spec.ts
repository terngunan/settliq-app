import { UnauthorizedException } from '@nestjs/common';
import { Test, TestingModule } from '@nestjs/testing';
import { getRepositoryToken } from '@nestjs/typeorm';
import { JwtService } from '@nestjs/jwt';
import {
  BadRequestException,
  ConflictException,
  UnauthorizedException,
} from '@nestjs/common';
import * as bcrypt from 'bcrypt';
import { AuthService } from './auth.service';
import { Merchant, MerchantStatus } from '../merchants/entities/merchant.entity';

describe('AuthService.login', () => {
  let service: AuthService;
  let merchantsRepo: { findOne: jest.Mock };
  let jwtService: { sign: jest.Mock };

  beforeEach(async () => {
    merchantsRepo = { findOne: jest.fn() };
    jwtService = { sign: jest.fn().mockReturnValue('signed-token') };

    const module: TestingModule = await Test.createTestingModule({
      providers: [
        AuthService,
        { provide: getRepositoryToken(Merchant), useValue: merchantsRepo },
        { provide: JwtService, useValue: jwtService },
      ],
    }).compile();

    service = module.get<AuthService>(AuthService);
  });

  const buildMerchant = (status: MerchantStatus): Merchant =>
    ({
      id: 'merchant-1',
      email: 'merchant@example.com',
      passwordHash: bcrypt.hashSync('correct-password', 4),
      status,
    } as Merchant);

  it('rejects suspended merchants with 401', async () => {
    merchantsRepo.findOne.mockResolvedValue(buildMerchant(MerchantStatus.SUSPENDED));

    await expect(
      service.login({ email: 'merchant@example.com', password: 'correct-password' }),
    ).rejects.toThrow(new UnauthorizedException('Merchant account is suspended or pending approval'));
    expect(jwtService.sign).not.toHaveBeenCalled();
  });

  it('rejects pending/inactive merchants with 401', async () => {
    merchantsRepo.findOne.mockResolvedValue(buildMerchant(MerchantStatus.INACTIVE));

      const merchant = await service.register({
        email: 'new@example.com',
        password: 'password123',
        businessName: 'New Biz',
        businessType: 'retail',
        country: 'US',
      } as any);

      expect(repository.create).toHaveBeenCalledWith(
        expect.objectContaining({ status: MerchantStatus.PENDING }),
      );
      expect(merchant.status).toBe(MerchantStatus.PENDING);
    });

    it('maps a concurrent email unique violation to ConflictException', async () => {
      repository.findOne.mockResolvedValue(null);
      repository.create.mockImplementation((data: Partial<Merchant>) =>
        mockMerchant(data),
      );
      (bcrypt.hash as jest.Mock).mockResolvedValue('hashed-password');
      const uniqueViolation = Object.assign(new Error('duplicate key'), {
        code: '23505',
        constraint: 'UQ_merchant_email',
      });
      repository.save.mockRejectedValue(uniqueViolation);

      await expect(
        service.register({
          email: 'race@example.com',
          password: 'password123',
          businessName: 'Race Biz',
          businessType: 'retail',
          country: 'US',
        } as any),
      ).rejects.toBeInstanceOf(ConflictException);
    });

    it('preserves unrelated database errors during registration', async () => {
      repository.findOne.mockResolvedValue(null);
      repository.create.mockImplementation((data: Partial<Merchant>) =>
        mockMerchant(data),
      );
      (bcrypt.hash as jest.Mock).mockResolvedValue('hashed-password');
      const dbError = Object.assign(new Error('connection lost'), {
        code: '08006',
      });
      repository.save.mockRejectedValue(dbError);

      await expect(
        service.register({
          email: 'db@example.com',
          password: 'password123',
          businessName: 'DB Biz',
          businessType: 'retail',
          country: 'US',
        } as any),
      ).rejects.toBe(dbError);
    });

    it('allows only one of two concurrent registrations for the same email', async () => {
      repository.findOne.mockResolvedValue(null);
      repository.create.mockImplementation((data: Partial<Merchant>) =>
        mockMerchant(data),
      );
      (bcrypt.hash as jest.Mock).mockResolvedValue('hashed-password');

      let inserted = false;
      repository.save.mockImplementation(async (m: Merchant) => {
        if (inserted) {
          throw Object.assign(new Error('duplicate key'), {
            code: '23505',
            constraint: 'UQ_merchant_email',
          });
        }
        inserted = true;
        return m;
      });

      const payload = {
        email: 'concurrent@example.com',
        password: 'password123',
        businessName: 'Concurrent Biz',
        businessType: 'retail',
        country: 'US',
      } as any;

      const results = await Promise.allSettled([
        service.register(payload),
        service.register(payload),
      ]);

      const fulfilled = results.filter((r) => r.status === 'fulfilled');
      const rejected = results.filter((r) => r.status === 'rejected');

      expect(fulfilled).toHaveLength(1);
      expect(rejected).toHaveLength(1);
      expect((rejected[0] as PromiseRejectedResult).reason).toBeInstanceOf(
        ConflictException,
      );
    });
  });

    it('rolls back merchant creation when persisting the initial session fails, allowing a clean retry', async () => {
      const stored = new Map<string, Merchant>();
      repository.findOne.mockImplementation(async ({ where }: any) =>
        stored.get(where.email) ?? null,
      );
      repository.create.mockImplementation((data: Partial<Merchant>) =>
        mockMerchant(data),
      );
      repository.save.mockImplementation(async (m: Merchant) => {
        stored.set(m.email, m);
        return m;
      });
      repository.delete = jest.fn(async (id: string) => {
        for (const [email, m] of stored.entries()) {
          if (m.id === id) {
            stored.delete(email);
          }
        }
        return { affected: 1 };
      });
      refreshTokenRepo.create.mockImplementation((data: any) => data);
      refreshTokenRepo.save.mockRejectedValueOnce(
        new Error('session persistence failure'),
      );
      (bcrypt.hash as jest.Mock).mockResolvedValue('hashed-password');

      const payload = {
        email: 'retry@example.com',
        password: 'password123',
        businessName: 'Retry Biz',
        businessType: 'retail',
        country: 'US',
      } as any;

      await expect(service.register(payload)).rejects.toThrow(
        'session persistence failure',
      );

      // No merchant should remain claimed after the failed session write.
      expect(stored.has(payload.email)).toBe(false);
      expect(repository.delete).toHaveBeenCalledWith('merchant-1');

      // Retry path: the same email can register again without a duplicate merchant.
      refreshTokenRepo.save.mockImplementation(async (data: any) => data);
      const retried = await service.register(payload);

      expect(retried.email).toBe(payload.email);
      expect(stored.size).toBe(1);
      expect(refreshTokenRepo.save).toHaveBeenCalledTimes(2);
    });

    await expect(
      service.login({ email: 'merchant@example.com', password: 'correct-password' }),
    ).rejects.toThrow(new UnauthorizedException('Merchant account is suspended or pending approval'));
    expect(jwtService.sign).not.toHaveBeenCalled();
  });

  it('allows active merchants to log in and receive tokens', async () => {
    merchantsRepo.findOne.mockResolvedValue(buildMerchant(MerchantStatus.ACTIVE));

    const result = await service.login({
      email: 'merchant@example.com',
      password: 'correct-password',
    });

    expect(result).toEqual({ accessToken: 'signed-token', refreshToken: 'signed-token' });
    expect(jwtService.sign).toHaveBeenCalledTimes(2);
  });
});
