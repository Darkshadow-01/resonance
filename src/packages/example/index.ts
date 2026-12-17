import { greetImpl } from './lib/impl';

/** Entry point: the package's public surface. Implementation stays in `lib/`. */
export function greet(name: string): string {
  return greetImpl(name);
}
