import { Injectable, UnauthorizedException } from '@nestjs/common';
import { PassportStrategy } from '@nestjs/passport';
import { ExtractJwt, Strategy } from 'passport-jwt';
import { ConfigService } from '@nestjs/config';
import { InjectRepository } from '@nestjs/typeorm';
import { Repository } from 'typeorm';
import { Merchant, MerchantStatus } from '../../merchants/entities/merchant.entity';
import { getJwtConfig, JwtScopeConfig } from '../jwt.config';

export interface JwtPayload {
  sub: string;
  email: string;
  role: string;
  iss?: string;
  aud?: string | string[];
}

function matchesAudience(
  tokenAud: string | string[] | undefined,
  expectedAud: string,
): boolean {
  if (typeof tokenAud === 'string') return tokenAud === expectedAud;
  if (Array.isArray(tokenAud)) return tokenAud.includes(expectedAud);
  return false;
}

@Injectable()
export class JwtStrategy extends PassportStrategy(Strategy) {
  private readonly jwtConfig: JwtScopeConfig;

  constructor(
    config: ConfigService,
    @InjectRepository(Merchant)
    private readonly merchantsRepo: Repository<Merchant>,
  ) {
    const jwtConfig = getJwtConfig(config);
    super({
      jwtFromRequest: ExtractJwt.fromAuthHeaderAsBearerToken(),
      ignoreExpiration: false,
      secretOrKey: jwtConfig.secret,
      ...(jwtConfig.allowLegacyUnscopedTokens
        ? {}
        : {
            issuer: jwtConfig.issuer,
            audience: jwtConfig.audience,
          }),
    });
    this.jwtConfig = jwtConfig;
  }

  async validate(payload: JwtPayload) {
    if (this.jwtConfig.allowLegacyUnscopedTokens) {
      const hasScopeClaims =
        payload.iss !== undefined || payload.aud !== undefined;
      if (hasScopeClaims) {
        if (payload.iss !== this.jwtConfig.issuer) {
          throw new UnauthorizedException('Invalid token issuer');
        }
        if (!matchesAudience(payload.aud, this.jwtConfig.audience)) {
          throw new UnauthorizedException('Invalid token audience');
        }
      }
    }

    const merchant = await this.merchantsRepo.findOne({ where: { id: payload.sub } });
    if (!merchant) throw new UnauthorizedException('Merchant not found');

    // Verify merchant is active (issue #87: prevent suspended merchants from using tokens)
    if (merchant.status !== MerchantStatus.ACTIVE) {
      throw new UnauthorizedException(`Merchant account is ${merchant.status} and cannot access the API`);
    }

    return { merchantId: merchant.id, email: merchant.email, role: merchant.role };
  }
}
