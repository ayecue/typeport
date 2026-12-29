import { ErrorCode } from '@typeport/duplex-core';
import { onTestFinished, vi } from 'vitest';

import { RelayPort } from '../../src/port.js';

export function createPortProbe(): {
  port: RelayPort;
  remote: MessagePort;
  forward: ReturnType<typeof vi.fn<(bytes: Uint8Array) => void>>;
  close: ReturnType<typeof vi.fn<(reason: ErrorCode) => void>>;
  inbox: unknown[];
} {
  const inbox: unknown[] = [];
  const forward = vi.fn<(bytes: Uint8Array) => void>();
  const close = vi.fn<(reason: ErrorCode) => void>();
  const port = new RelayPort(forward, close);
  const remote = port.remote;

  remote.onmessage = (event: MessageEvent) => {
    inbox.push(event.data);
  };

  port.open();

  onTestFinished(() => {
    port.disconnect(ErrorCode.ClosedChannel);
    remote.onmessage = null;
    remote.close();
  });

  return { port, remote, forward, close, inbox };
}
