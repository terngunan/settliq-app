import { UnauthorizedException } from '@nestjs/common';
import { Test, TestingModule } from '@nestjs/testing';
import { getRepositoryToken } from '@nestjs/typeorm';
import { JwtService } from '@nestjs/jwt';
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
