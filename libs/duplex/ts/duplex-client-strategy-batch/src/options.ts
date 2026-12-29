import type { Bundle } from '@typeport/duplex-strategy';

export interface ClientBatchOptions {
  readonly bundle: Bundle;
  readonly validates: boolean;
}
