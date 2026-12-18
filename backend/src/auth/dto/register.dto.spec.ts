import { plainToInstance } from 'class-transformer';
import { validate } from 'class-validator';
import { RegisterDto } from './register.dto';

describe('RegisterDto', () => {
  it('transforms email to lowercase and trims whitespace', async () => {
    const dto = plainToInstance(RegisterDto, {
      email: '  Merchant@Example.com  ',
      password: 'supersecret',
    });

    expect(dto.email).toBe('merchant@example.com');

    const errors = await validate(dto);
    expect(errors).toHaveLength(0);
  });

  it('rejects an invalid email', async () => {
    const dto = plainToInstance(RegisterDto, {
      email: 'not-an-email',
      password: 'supersecret',
    });

    const errors = await validate(dto);
    expect(errors.some((error) => error.property === 'email')).toBe(true);
  });

  it('accepts a 72-byte password containing multibyte characters', async () => {
    // 24 three-byte characters = 72 bytes
    const password = '\u00e9'.repeat(24);
    expect(Buffer.byteLength(password, 'utf8')).toBe(72);

    const dto = plainToInstance(RegisterDto, {
      email: 'merchant@example.com',
      password,
    });

    const errors = await validate(dto);
    expect(errors).toHaveLength(0);
  });

  it('rejects a 73-byte password containing multibyte characters', async () => {
    // 24 three-byte characters + 1 ASCII byte = 73 bytes
    const password = '\u00e9'.repeat(24) + 'a';
    expect(Buffer.byteLength(password, 'utf8')).toBe(73);

    const dto = plainToInstance(RegisterDto, {
      email: 'merchant@example.com',
      password,
    });

    const errors = await validate(dto);
    expect(errors.some((error) => error.property === 'password')).toBe(true);
  });
});
