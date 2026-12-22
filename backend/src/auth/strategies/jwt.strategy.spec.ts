import { ExecutionContext, UnauthorizedException } from '@nestjs/common';
import { ConfigModule, ConfigService } from '@nestjs/config';
import { JwtModule, JwtService } from '@nestjs/jwt';
import { Test } from '@nestjs/testing';
import { getRepositoryToken } from '@nestjs/typeorm';
import { AuthGuard } from '@nestjs/passport';
import { JwtStrategy } from './jwt.strategy';
import { getJwtConfig } from '../jwt.config';
import { Merchant, MerchantRole, MerchantStatus } from '../../merchants/entities/merchant.entity';

describe('JwtStrategy and JWT scope enforcement (#448)', () => {
  const secret = 'test-jwt-secret-key';
  const issuer = 'https://api.prod.settliq.io';
  const audience = 'settliq-merchant-api';

  const activeMerchant: Partial<Merchant> = {
    id: 'merchant-123',
    email: 'merchant@example.com',
    role: MerchantRole.MERCHANT,
    status: MerchantStatus.ACTIVE,
  };

  function makeConfig(overrides: Record<string, string | undefined> = {}): ConfigService {
    return new ConfigService({
      JWT_SECRET: secret,
      JWT_ISSUER: issuer,
      JWT_AUDIENCE: audience,
      ...overrides,
    });
  }

  function makeMerchantsRepo() {
    return {
      findOne: jest.fn().mockResolvedValue(activeMerchant),
    };
  }

  function makeExecutionContext(token: string): ExecutionContext {
    const request: Record<string, unknown> = {
      headers: { authorization: `Bearer ${token}` },
    };
    return {
      switchToHttp: () => ({
        getRequest: () => request,
        getResponse: () => ({}),
        getNext: () => ({}),
      }),
    } as unknown as ExecutionContext;
  }

  async function verifyViaGuard(
    token: string,
    configOverrides: Record<string, string | undefined> = {},
  ) {
    const config = makeConfig(configOverrides);
    const repo = makeMerchantsRepo();
    const strategy = new JwtStrategy(config, repo as never);
    const guard = new (AuthGuard('jwt'))();

    // Ensure the strategy is registered with passport under its default name ('jwt')
    expect(strategy.name).toBe('jwt');

    return guard.canActivate(makeExecutionContext(token));
  }

  it('issues tokens with configured issuer and audience in JwtModule', async () => {
    const moduleRef = await Test.createTestingModule({
      imports: [
        ConfigModule.forRoot({
          isGlobal: true,
          ignoreEnvFile: true,
          load: [
            () => ({
              JWT_SECRET: secret,
              JWT_ISSUER: issuer,
              JWT_AUDIENCE: audience,
              JWT_EXPIRES_IN: '1h',
            }),
          ],
        }),
        JwtModule.registerAsync({
          imports: [ConfigModule],
          useFactory: (config: ConfigService) => {
            const cfg = getJwtConfig(config);
            return {
              secret: cfg.secret,
              signOptions: {
                expiresIn: cfg.expiresIn,
                issuer: cfg.issuer,
                audience: cfg.audience,
              },
              verifyOptions: {
                issuer: cfg.issuer,
                audience: cfg.audience,
              },
            };
          },
          inject: [ConfigService],
        }),
      ],
      providers: [
        JwtStrategy,
        { provide: getRepositoryToken(Merchant), useValue: makeMerchantsRepo() },
      ],
    }).compile();

    const jwtService = moduleRef.get(JwtService);
    const token = jwtService.sign({
      sub: activeMerchant.id,
      email: activeMerchant.email,
      role: activeMerchant.role,
    });

    const decoded = jwtService.decode(token) as Record<string, unknown>;
    expect(decoded.iss).toBe(issuer);
    expect(decoded.aud).toBe(audience);
  });

  it('authenticates fixture tokens with matching issuer and audience', async () => {
    const jwtService = new JwtService({ secret });
    const token = jwtService.sign(
      { sub: activeMerchant.id, email: activeMerchant.email, role: activeMerchant.role },
      { issuer, audience, expiresIn: '1h' },
    );

    const allowed = await verifyViaGuard(token);
    expect(allowed).toBe(true);
  });

  it('rejects tokens minted for a different deployment issuer with UnauthorizedException', async () => {
    const jwtService = new JwtService({ secret });
    const token = jwtService.sign(
      { sub: activeMerchant.id, email: activeMerchant.email, role: activeMerchant.role },
      { issuer: 'https://api.staging.settliq.io', audience, expiresIn: '1h' },
    );

    await expect(verifyViaGuard(token)).rejects.toThrow(UnauthorizedException);
  });

  it('rejects tokens minted for a different audience with UnauthorizedException', async () => {
    const jwtService = new JwtService({ secret });
    const token = jwtService.sign(
      { sub: activeMerchant.id, email: activeMerchant.email, role: activeMerchant.role },
      { issuer, audience: 'other-service', expiresIn: '1h' },
    );

    await expect(verifyViaGuard(token)).rejects.toThrow(UnauthorizedException);
  });

  it('rejects unscoped legacy tokens by default', async () => {
    const jwtService = new JwtService({ secret });
    const legacyToken = jwtService.sign(
      { sub: activeMerchant.id, email: activeMerchant.email, role: activeMerchant.role },
      { expiresIn: '1h' },
    );

    await expect(verifyViaGuard(legacyToken)).rejects.toThrow(UnauthorizedException);
  });

  it('allows unscoped legacy tokens during transition while still rejecting mismatched scope', async () => {
    const jwtService = new JwtService({ secret });
    const legacyToken = jwtService.sign(
      { sub: activeMerchant.id, email: activeMerchant.email, role: activeMerchant.role },
      { expiresIn: '1h' },
    );
    const wrongIssuerToken = jwtService.sign(
      { sub: activeMerchant.id, email: activeMerchant.email, role: activeMerchant.role },
      { issuer: 'https://api.staging.settliq.io', audience, expiresIn: '1h' },
    );

    await expect(
      verifyViaGuard(legacyToken, { JWT_ALLOW_LEGACY_UNSCOPED_TOKENS: 'true' }),
    ).resolves.toBe(true);

    await expect(
      verifyViaGuard(wrongIssuerToken, { JWT_ALLOW_LEGACY_UNSCOPED_TOKENS: 'true' }),
    ).rejects.toThrow(UnauthorizedException);
  });
});
