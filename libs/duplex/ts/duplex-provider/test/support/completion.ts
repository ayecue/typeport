import type { AttemptCompletion } from '@typeport/duplex-channel/endpoint';
import { vi } from 'vitest';

import type { HandshakeOutcome } from '../../src/handshake/decision.js';

export function createCompletion(): {
  completion: AttemptCompletion<HandshakeOutcome>;
  complete: ReturnType<typeof vi.fn>;
} {
  const complete = vi.fn();

  return { completion: { isCurrent: true, complete }, complete };
}
