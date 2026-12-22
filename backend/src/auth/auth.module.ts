import { Global, Module } from '@nestjs/common';
import { JwtModule } from '@nestjs/jwt';
import { PassportModule } from '@nestjs/passport';
import { TypeOrmModule } from '@nestjs/typeorm';
import { ConfigModule, ConfigService } from '@nestjs/config';
import { AuthService } from './auth.service';
import { AuthController } from './auth.controller';
import { JwtStrategy } from './strategies/jwt.strategy';
import { ApiKeyStrategy } from './strategies/api-key.strategy';
import { JwtAuthGuard } from './guards/jwt.guard';
import { ApiKeyGuard } from './guards/api-key.guard';
import { RolesGuard } from './guards/roles.guard';
import { Merchant } from '../merchants/entities/merchant.entity';
import { MerchantApiKeyController } from '../merchants/merchant-api-key.controller';
import { RefreshToken } from './refresh-token.entity';
import { RefreshTokenCleanupService } from './refresh-token-cleanup.service';
import { getJwtConfig } from './jwt.config';

@Global()
@Module({
  imports: [
    TypeOrmModule.forFeature([Merchant, RefreshToken]),
    PassportModule,
    JwtModule.registerAsync({
      imports: [ConfigModule],
      useFactory: (config: ConfigService) => {
        const { secret, issuer, audience, expiresIn } = getJwtConfig(config);
        return {
          secret,
          signOptions: { expiresIn, issuer, audience },
          verifyOptions: { issuer, audience },
        };
      },
      inject: [ConfigService],
    }),
  ],
  controllers: [AuthController, MerchantApiKeyController],
  providers: [AuthService, JwtStrategy, ApiKeyStrategy, JwtAuthGuard, ApiKeyGuard, RolesGuard, RefreshTokenCleanupService],
  exports: [AuthService, JwtAuthGuard, ApiKeyGuard, RolesGuard, RefreshTokenCleanupService],
})
export class AuthModule {}
