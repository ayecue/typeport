import 'vitest';

declare module 'vitest' {
  export interface ProvidedContext {
    duplex: string;

    tests: string;

    rust: string;

    target: string;
  }
}
