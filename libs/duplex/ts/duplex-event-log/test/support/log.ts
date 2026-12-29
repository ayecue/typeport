import type { Transport } from '@typeport/duplex-transport';
import { ObservationFactory } from '@typeport/duplex-transport/observation';
import type { TransportEventSink } from '@typeport/duplex-transport/observation';
import { vi } from 'vitest';

import { createEventLog, takeLogReader, type LogOptions, type LogReader } from '../../src/index.js';
import { LogConfiguration } from '../../src/factory.js';
import { EventLog } from '../../src/log.js';
import { LogReader as LogReaderClass } from '../../src/reader.js';

export function attachLog(options?: LogOptions, transport = 'memory'): { sink: TransportEventSink; reader: LogReader } {
  const create = ObservationFactory.resolve('events', createEventLog(options))!;
  const owner = {};
  const sink = create(owner, transport);
  const reader = takeLogReader(owner as unknown as Transport)!;

  return { sink, reader };
}

export function createDerefProbe(initial: object | undefined): {
  ref: WeakRef<object>;
  deref: ReturnType<typeof vi.fn<() => object | undefined>>;
  setTarget(target: object | undefined): void;
} {
  let current = initial;
  const deref = vi.fn(() => current);

  return {
    ref: { deref, [Symbol.toStringTag]: 'WeakRef' },
    deref,
    setTarget(target: object | undefined): void {
      current = target;
    }
  };
}

export function createLogWithWeakTarget(
  options: LogOptions,
  initial: object | undefined = {}
): {
  log: EventLog;
  reader: LogReaderClass;
  setTarget(target: object | undefined): void;
  deref: ReturnType<typeof vi.fn<() => object | undefined>>;
} {
  const probe = createDerefProbe(initial);
  const log = new EventLog(LogConfiguration.resolve(options), 'memory');
  const reader = new LogReaderClass(log, probe.ref);

  return { log, reader, setTarget: probe.setTarget, deref: probe.deref };
}
