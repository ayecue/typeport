import { vi } from 'vitest';
import type { Receiver } from '@typeport/duplex-transport';
import { Downstream, RecordReader } from '@typeport/duplex-transport-http';

import { HttpDriver } from '../../src/index.js';
import { Session } from '../../src/session.js';
import type { Backlog } from '../../src/session/backlog.js';

export function setup(limit = 16 * 1024 * 1024) {
  const session = new Session(limit, undefined);
  const driver = new HttpDriver(session, Downstream.LongPoll);
  const receiver = {
    receive: vi.fn<Receiver['receive']>(),
    handleDisconnect: vi.fn<Receiver['handleDisconnect']>(),
    resumeWrites: vi.fn<() => void>()
  };

  return { session, driver, receiver };
}

export function collect(backlog: Backlog, sequence = 0n): [bigint, number[]][] {
  const batches: [bigint, number[]][] = [];
  const collection = backlog.collect(sequence);

  if (collection !== undefined)
    new RecordReader(1024, false).process(collection.records, (number, batch) => batches.push([number, [...batch]]));

  return batches;
}
