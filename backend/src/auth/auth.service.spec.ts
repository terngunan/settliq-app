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
