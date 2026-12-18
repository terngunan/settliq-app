import { MigrationInterface, QueryRunner, Table } from 'typeorm';

/**
 * Baseline schema for the tables mapped by the entities in this app.
 *
 * Creates the schema as it existed before the migrations that follow this one
 * (`DropMerchantPlaintextApiKey`, `AddMerchantApiKeyLookupHash`), so an empty
 * PostgreSQL database reaches the expected schema by running all migrations in order.
 *
 * Each table is created only when it does not already exist. Databases that were
 * created before migrations were tracked are therefore left untouched here; see
 * MIGRATIONS.md for the onboarding path.
 */
export class BaselineSchema1728900000000 implements MigrationInterface {
  public async up(queryRunner: QueryRunner): Promise<void> {
    if (!(await queryRunner.hasTable('merchants'))) {
      await queryRunner.createTable(
        new Table({
          name: 'merchants',
          columns: [
            { name: 'id', type: 'uuid', isPrimary: true, default: 'gen_random_uuid()' },
            { name: 'email', type: 'varchar', length: '255' },
            { name: 'password_hash', type: 'varchar', length: '255' },
            { name: 'business_name', type: 'varchar', length: '255' },
            { name: 'business_type', type: 'varchar', length: '100' },
            { name: 'country', type: 'varchar', length: '2' },
            {
              name: 'status',
              type: 'enum',
              enum: ['active', 'inactive', 'suspended'],
              enumName: 'merchants_status_enum',
              default: "'active'",
            },
            {
              name: 'role',
              type: 'enum',
              enum: ['merchant', 'admin', 'superadmin'],
              enumName: 'merchants_role_enum',
              default: "'merchant'",
            },
            // Legacy plaintext key column; removed by DropMerchantPlaintextApiKey.
            { name: 'apiKey', type: 'varchar', isNullable: true },
            { name: 'api_key_hash', type: 'varchar', length: '255', isNullable: true },
            { name: 'fee_rate', type: 'decimal', precision: 5, scale: 4, default: 0.015 },
            { name: 'sandbox_mode', type: 'boolean', default: false },
            { name: 'created_at', type: 'timestamp', default: 'now()' },
            { name: 'updated_at', type: 'timestamp', default: 'now()' },
            { name: 'deleted_at', type: 'timestamp', isNullable: true },
          ],
          indices: [{ name: 'IDX_merchants_email', columnNames: ['email'], isUnique: true }],
        }),
      );
    }

    if (!(await queryRunner.hasTable('refresh_tokens'))) {
      await queryRunner.createTable(
        new Table({
          name: 'refresh_tokens',
          columns: [
            { name: 'id', type: 'uuid', isPrimary: true, default: 'gen_random_uuid()' },
            { name: 'tokenHash', type: 'varchar' },
            { name: 'merchantId', type: 'uuid' },
            { name: 'expiresAt', type: 'timestamp' },
          ],
          indices: [{ name: 'IDX_refresh_tokens_tokenHash', columnNames: ['tokenHash'], isUnique: true }],
          foreignKeys: [
            {
              name: 'FK_refresh_tokens_merchantId',
              columnNames: ['merchantId'],
              referencedTableName: 'merchants',
              referencedColumnNames: ['id'],
              onDelete: 'CASCADE',
            },
          ],
        }),
      );
    }

    if (!(await queryRunner.hasTable('waitlist_entries'))) {
      await queryRunner.createTable(
        new Table({
          name: 'waitlist_entries',
          columns: [
            { name: 'id', type: 'uuid', isPrimary: true, default: 'gen_random_uuid()' },
            { name: 'email', type: 'varchar' },
            { name: 'username', type: 'varchar' },
            { name: 'referralCode', type: 'varchar', isNullable: true },
            { name: 'referrals', type: 'integer', default: 0 },
            { name: 'businessName', type: 'varchar', isNullable: true },
            { name: 'country', type: 'varchar', isNullable: true },
            { name: 'unsubscribed', type: 'boolean', default: false },
            { name: 'unsubscribeToken', type: 'varchar', isNullable: true },
            { name: 'createdAt', type: 'timestamp', default: 'now()' },
            { name: 'updatedAt', type: 'timestamp', default: 'now()' },
          ],
          indices: [
            { name: 'IDX_waitlist_entries_email', columnNames: ['email'], isUnique: true },
            { name: 'IDX_waitlist_entries_username', columnNames: ['username'], isUnique: true },
          ],
        }),
      );
    }
  }

  public async down(queryRunner: QueryRunner): Promise<void> {
    await queryRunner.dropTable('refresh_tokens', true);
    await queryRunner.dropTable('waitlist_entries', true);
    await queryRunner.dropTable('merchants', true);
    await queryRunner.query('DROP TYPE IF EXISTS "merchants_status_enum"');
    await queryRunner.query('DROP TYPE IF EXISTS "merchants_role_enum"');
  }
}
