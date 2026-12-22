import { ConfigService } from '@nestjs/config';

export const DEFAULT_JWT_ISSUER = 'settliq-api';
export const DEFAULT_JWT_AUDIENCE = 'settliq-api';

export interface JwtScopeConfig {
  secret: string;
  issuer: string;
  audience: string;
  expiresIn: string;
  allowLegacyUnscopedTokens: boolean;
}

/**
 * Resolve JWT signing and verification settings from environment configuration.
 *
 * `JWT_ISSUER` and `JWT_AUDIENCE` scope bearer tokens to a specific
 * deployment and intended consumer. `JWT_ALLOW_LEGACY_UNSCOPED_TOKENS=true`
 * enables a temporary transition window for pre-existing tokens that lack
 * `iss` and `aud` claims; tokens carrying a mismatched `iss` or `aud` are
 * always rejected.
 */
export function getJwtConfig(config: ConfigService): JwtScopeConfig {
  const secret = config.get<string>('JWT_SECRET');
  if (!secret) {
    throw new Error(
      'JWT_SECRET environment variable is not set. Refusing to start with an insecure fallback.',
    );
  }

  return {
    secret,
    issuer: config.get<string>('JWT_ISSUER') || DEFAULT_JWT_ISSUER,
    audience: config.get<string>('JWT_AUDIENCE') || DEFAULT_JWT_AUDIENCE,
    expiresIn: config.get<string>('JWT_EXPIRES_IN', '7d'),
    allowLegacyUnscopedTokens:
      config.get<string>('JWT_ALLOW_LEGACY_UNSCOPED_TOKENS') === 'true',
  };
}
