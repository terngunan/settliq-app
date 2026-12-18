/**
 * Resolves whether the Swagger docs route should be mounted.
 *
 * SWAGGER_ENABLED accepts "true" or "false" (case-insensitive). Unset defaults
 * to enabled so existing deployments keep their current behaviour. Any other
 * value fails fast at startup rather than silently exposing or hiding docs.
 */
export function isSwaggerEnabled(
  value: string | undefined = process.env.SWAGGER_ENABLED,
): boolean {
  if (value === undefined || value.trim() === '') {
    return true;
  }

  const normalized = value.trim().toLowerCase();
  if (normalized === 'true') {
    return true;
  }
  if (normalized === 'false') {
    return false;
  }

  throw new Error(
    `Invalid SWAGGER_ENABLED value "${value}": expected "true" or "false"`,
  );
}
