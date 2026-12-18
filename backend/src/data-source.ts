import 'reflect-metadata';
import { DataSource } from 'typeorm';
import { RefreshToken } from './auth/refresh-token.entity';
import { Merchant } from './merchants/entities/merchant.entity';
import { WaitlistEntry } from './waitlist/entities/waitlist.entity';

/**
 * TypeORM CLI data source used by `npm run migration:run` / `migration:revert`.
 * Connects via DATABASE_URL; set DATABASE_CA to enable strict TLS verification.
 */
export default new DataSource({
  type: 'postgres',
  url: process.env.DATABASE_URL,
  ssl: process.env.DATABASE_CA ? { ca: process.env.DATABASE_CA, rejectUnauthorized: true } : undefined,
  entities: [Merchant, RefreshToken, WaitlistEntry],
  migrations: [__dirname + '/migrations/*.{ts,js}'],
  synchronize: false,
});
