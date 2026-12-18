import { ApiProperty } from '@nestjs/swagger';
import { Merchant } from '../../merchants/entities/merchant.entity';

export class PublicMerchantProfileDto {
  @ApiProperty({ description: 'Merchant identifier' })
  id: string;

  @ApiProperty({ description: 'Merchant email address' })
  email: string;

  @ApiProperty({ description: 'Merchant display name' })
  name: string;

  @ApiProperty({ description: 'Merchant account status' })
  status: string;

  @ApiProperty({ description: 'Merchant creation timestamp' })
  createdAt: Date;

  @ApiProperty({ description: 'Merchant last update timestamp' })
  updatedAt: Date;
}

export class AuthTokenResponseDto {
  @ApiProperty({ description: 'Short-lived JWT access token' })
  accessToken: string;

  @ApiProperty({ description: 'Opaque refresh token for obtaining new access tokens' })
  refreshToken: string;

  @ApiProperty({
    description: 'Public merchant profile (passwordHash and apiKeyHash excluded)',
    type: PublicMerchantProfileDto,
  })
  merchant: Omit<Merchant, 'passwordHash' | 'apiKeyHash'>;
}
