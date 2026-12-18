# Database migrations

Requires PostgreSQL 13+ (the baseline uses `gen_random_uuid()`).

Set `DATABASE_URL` (and optionally `DATABASE_CA`, see `.env.example`), then run from `backend/`:

```bash
npm run migration:run      # apply pending migrations
npm run migration:revert   # revert the most recent migration
```

Migrations are applied in timestamp order. The first one, `BaselineSchema1728900000000`,
creates `merchants`, `refresh_tokens` and `waitlist_entries` as they were before the
later migrations. The later migrations then bring `merchants` to the current schema.

## Fresh (empty) database

```bash
npm run migration:run
```

All three migrations run in order. No data is touched because the database is empty.

## Existing database

Check whether the database already has the app tables:

```sql
SELECT table_name FROM information_schema.tables WHERE table_schema = 'public';
```

### A. Tables exist, `migrations` table is missing or empty (created before migrations were tracked)

1. Take a backup first: `pg_dump "$DATABASE_URL" > settliq-pre-migration.sql`
2. Run `npm run migration:run`.

The baseline skips every table that already exists, so it changes nothing. The
`DropMerchantPlaintextApiKey` migration drops the legacy `apiKey` column, if present. Its
values are raw API keys, which must not be kept at rest. `AddMerchantApiKeyLookupHash` then
adds `apiKeyLookupHash`. Merchant rows are kept.

Merchants that existed before this step have `apiKeyLookupHash = NULL`. **Their API keys
will not authenticate until the keys are rotated** through the normal rotation flow.

### B. Database already has the current schema (includes `apiKeyLookupHash`)

Record the migrations that were already applied by hand, so they are not run again:

```sql
CREATE TABLE IF NOT EXISTS migrations (
  id SERIAL PRIMARY KEY,
  timestamp BIGINT NOT NULL,
  name VARCHAR NOT NULL
);
INSERT INTO migrations (timestamp, name) VALUES
  (1728900000000, 'BaselineSchema1728900000000'),
  (1728999456000, 'DropMerchantPlaintextApiKey1728999456000'),
  (1729082844000, 'AddMerchantApiKeyLookupHash1729082844000');
```

Then run `npm run migration:run`, which should report no pending migrations. Back up the
database before this step.
