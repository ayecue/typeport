import { SecurityLevel, ErrorCode, Role } from '@typeport/duplex-core';
import {
  Bundle,
  ReceiveOutcomeKind,
  Submission,
  Transport,
  type RecordCapacity,
  type SecurityFactory
} from '../../src/index.js';
import { vi } from 'vitest';

import { ContextRegistry, type TransportContext } from '../../src/context.js';
import type { Endpoint } from '../../src/endpoint/table.js';
import { collectPayloads, ROUTE } from './egress.js';
import { FailingScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { MemoryDriver } from './drivers.js';

export const LIMIT = 1024 * 1024;
export const FULL: RecordCapacity = { available: 0, limit: LIMIT };
export const FREE: RecordCapacity = { available: LIMIT, limit: LIMIT };
export const CONNECTED = { ...ROUTE, connection: 5 };

class BoundedDriver extends MemoryDriver {
  capacity: RecordCapacity | undefined = FREE;
  notifies = false;

  override get recordCapacity(): RecordCapacity | undefined {
    return this.capacity;
  }

  override get notifiesCapacity(): boolean {
    return this.notifies;
  }

  override submit(batch: Uint8Array, sequence: number): Submission {
    if (this.capacity !== undefined && batch.length > this.capacity.available)
      return Submission.fail(ErrorCode.Overload);

    return super.submit(batch, sequence);
  }
}

const OVERHEAD = 80;

/** Adds `OVERHEAD` bytes to each batch and counts the seals. */
export function createSealer(batchOverhead = OVERHEAD) {
  const seal = vi.fn((batch: Uint8Array) => {
    const record = new Uint8Array(batch.length + OVERHEAD);

    record.set(batch);

    return record;
  });
  const security: SecurityFactory = {
    level: SecurityLevel.Encrypted,
    signsBatches: false,
    batchOverhead,
    createSession: () => ({
      isReady: true,
      startHandshake: () => undefined,
      seal,
      unseal: () => ({ kind: ReceiveOutcomeKind.NoOutput })
    })
  };

  return { seal, security };
}

interface WriterFixture {
  driver: BoundedDriver;
  scheduler: FailingScheduler;
  transport: Transport;
  writer: TransportContext['writer'];
  send(value: number, route?: typeof ROUTE, size?: number): void;
  takeValues(): (number | undefined)[];
}

export function createWriter(security?: SecurityFactory): WriterFixture {
  const driver = new BoundedDriver();
  const scheduler = new FailingScheduler();
  const owner = Transport.prepare(driver, { scheduler, ...(security === undefined ? {} : { security }) });
  const { transport } = owner;
  const { writer, reserve } = ContextRegistry.get(transport);
  const endpoint: Endpoint = { close() {}, handleDisconnect() {}, receive() {} };
  const attachment = reserve(ROUTE.channel, Role.Client, endpoint);

  attachment.publish();
  attachment.start();
  owner.start();

  const send = (value: number, route = ROUTE, size = 100) => {
    writer.begin(route, Bundle.COMMON, 0).writeRawFrame(0, new Uint8Array(size).fill(value));
    writer.commit();
  };

  const takeValues = () => collectPayloads(driver.postedBatches.splice(0)).map((payload) => payload[0]);

  return { driver, scheduler, transport, writer, send, takeValues };
}
