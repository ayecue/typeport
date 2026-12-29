import type { RelayRegistration, RelayTarget } from '@typeport/duplex-transport/relay';
import { vi } from 'vitest';

import type { RelayPort } from '../../src/port.js';
import { RelayShutdown } from '../../src/shutdown.js';

export function createShutdownProbe(): {
  shutdown: RelayShutdown;
  registration: { detach: ReturnType<typeof vi.fn> };
  port: { disconnect: ReturnType<typeof vi.fn> };
  target: { close: ReturnType<typeof vi.fn> };
} {
  const registration = { detach: vi.fn() };
  const port = { disconnect: vi.fn() };
  const target = { close: vi.fn() };
  const shutdown = new RelayShutdown(registration as unknown as RelayRegistration, port as unknown as RelayPort);

  return { shutdown, registration, port, target };
}
