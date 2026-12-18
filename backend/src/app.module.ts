import { Module } from '@nestjs/common';
import { ConfigModule } from '@nestjs/config';
import { TypeOrmModule } from '@nestjs/typeorm';
import { AuthModule } from './auth/auth.module';
import { HealthModule } from './health/health.module';
import { WaitlistModule } from './waitlist/waitlist.module';

// AuthModule owns the merchant entity and the merchant API-key controller,
// so there is no separate MerchantsModule.
@Module({
  imports: [
    ConfigModule.forRoot({ isGlobal: true }),
    TypeOrmModule.forRoot({ autoLoadEntities: true }),
    AuthModule,
    HealthModule,
    WaitlistModule,
  ],
})
export class AppModule {}
