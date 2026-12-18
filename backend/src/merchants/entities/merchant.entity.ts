import {
  Column,
  CreateDateColumn,
  DeleteDateColumn,
  Entity,
  Index,
  PrimaryGeneratedColumn,
  UpdateDateColumn,
} from 'typeorm';
import { Exclude } from 'class-transformer';
import { ApiProperty } from '@nestjs/swagger';

export enum MerchantRole {
  MERCHANT = 'merchant',
  ADMIN = 'admin',
  SUPERADMIN = 'superadmin',
}

export enum MerchantStatus {
  ACTIVE = 'active',
  INACTIVE = 'inactive',
  SUSPENDED = 'suspended',
}

@Entity('merchants')
export class Merchant {
  @ApiProperty({ format: 'uuid' })
  @PrimaryGeneratedColumn('uuid')
  id: string;

  @ApiProperty({ example: 'merchant@example.com' })
  @Index('UQ_merchants_email', { unique: true })
  @Column({ type: 'varchar', length: 255 })
  email: string;

  @Exclude()
  @Column({ type: 'varchar', length: 255, name: 'password_hash' })
  passwordHash: string;

  @ApiProperty({ example: 'Acme Store' })
  @Column({ type: 'varchar', length: 255, name: 'business_name' })
  businessName: string;

  @ApiProperty({ example: 'retail' })
  @Column({ type: 'varchar', length: 100, name: 'business_type' })
  businessType: string;

  @ApiProperty({ example: 'US' })
  @Column({ type: 'varchar', length: 2 })
  country: string;

  @ApiProperty({ enum: MerchantStatus, default: MerchantStatus.ACTIVE })
  @Column({
    type: 'enum',
    enum: MerchantStatus,
    default: MerchantStatus.ACTIVE,
  })
  status: MerchantStatus;

  @ApiProperty({ enum: MerchantRole, default: MerchantRole.MERCHANT })
  @Column({
    type: 'enum',
    enum: MerchantRole,
    default: MerchantRole.MERCHANT,
  })
  role: MerchantRole;

  @Exclude()
  @Column({ type: 'varchar', length: 255, name: 'api_key_hash', nullable: true })
  apiKeyHash: string | null;

  @Index('IDX_merchants_apiKeyLookupHash')
  @Column({ type: 'varchar', nullable: true, default: null })
  apiKeyLookupHash: string | null;

  @ApiProperty({ example: 0.015 })
  @Column({
    type: 'decimal',
    precision: 5,
    scale: 4,
    default: 0.015,
    transformer: {
      to: (value: number) => value,
      from: (value: string) => parseFloat(value),
    },
  })
  feeRate: number;

  @ApiProperty({ default: false })
  @Column({ type: 'boolean', name: 'sandbox_mode', default: false })
  sandboxMode: boolean;

  @ApiProperty({ type: String, format: 'date-time' })
  @CreateDateColumn({ name: 'created_at' })
  createdAt: Date;

  @ApiProperty({ type: String, format: 'date-time' })
  @UpdateDateColumn({ name: 'updated_at' })
  updatedAt: Date;

  @ApiProperty({ type: String, format: 'date-time', nullable: true })
  @DeleteDateColumn({ name: 'deleted_at', nullable: true })
  deletedAt: Date | null;
}
