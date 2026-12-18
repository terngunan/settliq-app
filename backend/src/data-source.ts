import 'reflect-metadata';
import { DataSource, DataSourceOptions } from 'typeorm';
import { Merchant } from './merchants/entities/merchant.entity';
import { RefreshToken } from './auth/refresh-token.entity';
import { WaitlistEntry } from './waitlist/entities/waitlist.entity';
import { DropMerchantPlaintextApiKey1728999456000 } from './migrations/1728999456000-DropMerchantPlaintextApiKey';
import { AddMerchantApiKeyLookupHash1729082844000 } from './migrations/1729082844000-AddMerchantApiKeyLookupHash';

/**
 * Standalone DataSource used by the TypeORM CLI (`pnpm run typeorm -- <cmd>`).
 *
 * Config is read explicitly from process.env. Schema synchronization is always
 * disabled: schema changes must go through migrations.
 */
export function buildDataSourceOptions(env: NodeJS.ProcessEnv = process.env): DataSourceOptions {
  const url = env.DATABASE_URL;
  if (!url) {
    throw new Error('DATABASE_URL environment variable is not set.');
  }

  const isProd = env.NODE_ENV === 'production';
  const ssl = isProd
    ? { rejectUnauthorized: true, ...(env.DATABASE_CA ? { ca: env.DATABASE_CA } : {}) }
    : false;

  return {
    type: 'postgres',
    url,
    ssl,
    entities: [Merchant, RefreshToken, WaitlistEntry],
    migrations: [DropMerchantPlaintextApiKey1728999456000, AddMerchantApiKeyLookupHash1729082844000],
    synchronize: false,
    migrationsRun: false,
    logging: false,
  };
}

export const AppDataSource = new DataSource(buildDataSourceOptions());

export default AppDataSource;
