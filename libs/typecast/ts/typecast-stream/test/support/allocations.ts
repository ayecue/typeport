import { vi } from 'vitest';

const MAX_ALLOCATION = 1024 * 1024;

/** Returns the lengths of the arrays that `run` allocates. Fails an allocation above 1 MiB before it happens. */
export function recordAllocations(run: () => void): number[] {
  const lengths: number[] = [];

  vi.stubGlobal(
    'Uint8Array',
    new Proxy(Uint8Array, {
      construct(target, args, newTarget) {
        const [length] = args as unknown[];

        if (typeof length === 'number') {
          lengths.push(length);
          if (length > MAX_ALLOCATION) throw new RangeError(`an allocation of ${length} bytes`);
        }

        return Reflect.construct(target, args, newTarget) as object;
      }
    })
  );
  try {
    run();
  } finally {
    vi.unstubAllGlobals();
  }

  return lengths;
}
