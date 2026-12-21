import { NestFactory, Reflector } from '@nestjs/core';
import { ClassSerializerInterceptor } from '@nestjs/common';
import { DocumentBuilder, SwaggerModule } from '@nestjs/swagger';
import { AppModule } from './app.module';
import { configureCors } from './common/cors';
import { AllExceptionsFilter } from './common/filters/all-exceptions.filter';
import { isSwaggerEnabled } from './common/swagger-policy';

async function bootstrap() {
  const app = await NestFactory.create(AppModule);

  // Issue #47: Register a global exception filter to sanitize unhandled errors
  // and prevent internal stack traces or database details from reaching clients.
  app.useGlobalFilters(new AllExceptionsFilter());

  app.setGlobalPrefix('api/v1', { exclude: ['metrics'] });
  app.useGlobalInterceptors(new ClassSerializerInterceptor(app.get(Reflector)));

  configureCors(app);

  if (isSwaggerEnabled()) {
    const config = new DocumentBuilder()
      .setTitle('Settliq API')
      .setDescription('Merchant registration, API key auth, waitlist export & GDPR')
      .setVersion('1.0')
      .addBearerAuth()
      .addApiKey({ type: 'apiKey', in: 'header', name: 'x-api-key' }, 'x-api-key')
      .build();

    SwaggerModule.setup('docs', app, SwaggerModule.createDocument(app, config));
  }

  // Issue #354: Close the HTTP listener and module resources (e.g. database pools)
  // on SIGTERM/SIGINT, and force-exit if graceful shutdown exceeds the budget.
  app.enableShutdownHooks();
  const shutdownTimeoutMs = Number(process.env.SHUTDOWN_TIMEOUT_MS ?? 10_000);
  for (const signal of ['SIGTERM', 'SIGINT'] as const) {
    process.once(signal, () => {
      const forceExit = setTimeout(() => process.exit(1), shutdownTimeoutMs);
      forceExit.unref();
    });
  }

  await app.listen(process.env.PORT ?? 3000);
}

bootstrap();
