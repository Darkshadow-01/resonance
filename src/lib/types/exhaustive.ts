/** Compile-time & runtime exhaustiveness guard for discriminated unions. */
export function assertNever(value: never, message?: string): never {
  throw new Error(message ?? `Unhandled discriminated union variant: ${JSON.stringify(value)}`);
}
