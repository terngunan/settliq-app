import { Transform } from 'class-transformer';
import { IsEmail, IsString, MaxLength, MinLength, Validate } from 'class-validator';
import { ValidatorConstraint, ValidatorConstraintInterface } from 'class-validator';

const BCRYPT_MAX_PASSWORD_BYTES = 72;

@ValidatorConstraint({ name: 'maxPasswordBytes', async: false })
export class MaxPasswordBytesConstraint implements ValidatorConstraintInterface {
  validate(value: unknown): boolean {
    if (typeof value !== 'string') {
      return true;
    }
    return Buffer.byteLength(value, 'utf8') <= BCRYPT_MAX_PASSWORD_BYTES;
  }

  defaultMessage(): string {
    return `password must be at most ${BCRYPT_MAX_PASSWORD_BYTES} bytes in UTF-8`;
  }
}

export class RegisterDto {
  @Transform(({ value }) =>
    typeof value === 'string' ? value.trim().toLowerCase() : value,
  )
  @IsEmail()
  email: string;

  @IsString()
  @MinLength(8)
  @MaxLength(BCRYPT_MAX_PASSWORD_BYTES)
  @Validate(MaxPasswordBytesConstraint)
  password: string;
}
