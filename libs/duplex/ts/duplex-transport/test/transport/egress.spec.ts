import { describe, expect, it } from 'vitest';

import { Egress } from '../../src/output/batch/egress.js';
import { Bundle, ChannelError } from '../../src/index.js';
import { ErrorCode } from '@typeport/duplex-core';
import { BATCH_BYTES, flushAll, OTHER, collectPayloads, ROUTE, write } from '../support/egress.js';

describe('the egress of a transport', () => {
  it('should transfer batches while later bundles and fragments need the outbox', () => {
    const egress = new Egress();
    const payloads = [
      Uint8Array.of(1),
      new Uint8Array(BATCH_BYTES - 32).fill(2),
      new Uint8Array(2 * BATCH_BYTES + 7).fill(3),
      Uint8Array.of(4)
    ];
    const received: Uint8Array[] = [];

    payloads.forEach((payload, index) => {
      write(egress, { ...ROUTE, connection: 5 }, payload, undefined, Bundle.createWithKey(index + 1));
    });
    while (!egress.isEmpty) {
      egress.flush((batch) => {
        expect(batch.constructor).toBe(Uint8Array);
        expect(batch.buffer.byteLength).toBe(batch.byteLength);
        received.push(structuredClone(batch, { transfer: [batch.buffer] }));
        expect(batch.byteLength).toBe(0);
      });
    }

    expect(collectPayloads(received, ROUTE.channel)).toEqual(payloads);
  });

  it('should reject writes at the transport buffer limit', () => {
    const egress = new Egress();

    write(egress, ROUTE, new Uint8Array(16 * 1024 * 1024));

    const writeBeyondCapacity = () => write(egress, ROUTE, new Uint8Array(1));

    expect(writeBeyondCapacity).toThrow(ChannelError.reject(ErrorCode.Overload));
  });

  it('should reject writes at the combined driver and transport buffer limit', () => {
    const writeWithinCapacity = () =>
      write(new Egress(), ROUTE, new Uint8Array(1), undefined, Bundle.COMMON, 16 * 1024 * 1024 - 1);
    const writeBeyondCapacity = () =>
      write(new Egress(), ROUTE, new Uint8Array(1), undefined, Bundle.COMMON, 16 * 1024 * 1024);

    expect(writeWithinCapacity).not.toThrow();
    expect(writeBeyondCapacity).toThrow(ChannelError.reject(ErrorCode.Overload));
  });

  it('should reject oversized frames without partial writes', () => {
    const egress = new Egress();
    const writeBeyondCapacity = () => write(egress, ROUTE, new Uint8Array(100), 100);

    expect(writeBeyondCapacity).toThrow(ChannelError.reject(ErrorCode.Overload));
    expect(egress.isEmpty).toBe(true);
  });

  it('should send frames in order across batches', () => {
    const egress = new Egress();

    for (let index = 0; index < 200; index++) write(egress, ROUTE, new Uint8Array(1000).fill(index));

    const sentBatches = flushAll(egress);

    expect(sentBatches).toHaveLength(4);
    expect(sentBatches.every((batch) => batch.length <= BATCH_BYTES + 16)).toBe(true);
    expect(collectPayloads(sentBatches).map((payload) => payload[0])).toEqual(
      Array.from({ length: 200 }, (_, index) => index)
    );
  });

  it('should split large frames into batch sized fragments', () => {
    const egress = new Egress();
    const frame = Uint8Array.from({ length: 300_000 }, (_, index) => index & 0xff);

    write(egress, ROUTE, frame);

    const sentBatches = flushAll(egress);

    expect(sentBatches).toHaveLength(Math.floor(300_000 / BATCH_BYTES) + 1);
    expect(sentBatches.every((batch) => batch.length <= BATCH_BYTES + 16)).toBe(true);
    expect(collectPayloads(sentBatches, ROUTE.channel)).toEqual([frame]);
  });

  it('should share batches across channels during fragmentation', () => {
    const egress = new Egress();
    const large = new Uint8Array(4 * BATCH_BYTES).fill(1);
    const small = new Uint8Array(100).fill(2);

    write(egress, ROUTE, large);
    write(egress, OTHER, small);

    const first: Uint8Array[] = [];

    egress.flush((batch) => first.push(batch));
    expect(first).toHaveLength(1);
    expect(first[0]!.length).toBeLessThanOrEqual(BATCH_BYTES / 2 + 16 * 1024);

    const sentBatches = [...first, ...flushAll(egress)];

    expect(collectPayloads(sentBatches, OTHER.channel)).toEqual([small]);
    expect(collectPayloads(sentBatches, ROUTE.channel)).toEqual([large]);
  });

  it('should allocate uneven batch shares in whole bytes as channels finish', () => {
    const egress = new Egress();
    const payloads = [30_000, 70_000, 120_000].map((length, channel) =>
      Uint8Array.from({ length }, (_, index) => (index + channel) & 0xff)
    );

    payloads.forEach((payload, index) => write(egress, { ...ROUTE, channel: index + 1 }, payload));

    const batches = flushAll(egress);

    expect(batches).toHaveLength(4);
    payloads.forEach((payload, index) => expect(collectPayloads(batches, index + 1)).toEqual([payload]));
  });

  it('should stop after the first frame exceeding the channel share', () => {
    const egress = new Egress();
    const large = new Uint8Array(BATCH_BYTES / 5 + 1000).fill(5);

    write(egress, ROUTE, large);
    write(egress, { ...ROUTE, connection: 7 }, new Uint8Array(10).fill(6));
    for (let channel = 2; channel <= 5; channel++) write(egress, { ...OTHER, channel }, new Uint8Array(10).fill(7));

    const first: Uint8Array[] = [];

    egress.flush((batch) => first.push(batch));
    expect(collectPayloads(first, ROUTE.channel)).toEqual([large]);
  });

  it('should preserve frame order after a fragmented frame', () => {
    const egress = new Egress();
    const large = new Uint8Array(2 * BATCH_BYTES).fill(3);
    const after = new Uint8Array(10).fill(4);

    write(egress, ROUTE, large);
    write(egress, ROUTE, after);

    const sentBatches = flushAll(egress);

    expect(collectPayloads(sentBatches, ROUTE.channel)).toEqual([large, after]);
  });

  it('should compact complete frames and a fragment after commit', () => {
    const egress = new Egress();
    const payloads = [
      new Uint8Array(40_000).fill(1),
      new Uint8Array(40_000).fill(2),
      new Uint8Array(40_000).fill(3),
      new Uint8Array(120_000).fill(4)
    ];

    for (const payload of payloads) write(egress, ROUTE, payload);

    const batches: Uint8Array[] = [];

    for (let count = 0; !egress.isEmpty && count < 10; count++) egress.flush((batch) => batches.push(batch));

    expect(egress.isEmpty).toBe(true);
    expect(collectPayloads(batches, ROUTE.channel)).toEqual(payloads);
  });

  it('should flush one batch per bundle in write order', () => {
    const egress = new Egress();

    for (let key = 1; key <= 3; key++) {
      write(egress, ROUTE, Uint8Array.of(key), undefined, Bundle.createWithKey(key));
      write(egress, OTHER, Uint8Array.of(10 + key), undefined, Bundle.createWithKey(key));
    }

    const sentBatches: Uint8Array[] = [];

    egress.flush((batch) => sentBatches.push(batch));
    expect(sentBatches).toHaveLength(3);
    expect(egress.isEmpty).toBe(true);
    sentBatches.forEach((batch, index) => {
      expect(collectPayloads([batch], ROUTE.channel)).toEqual([Uint8Array.of(index + 1)]);
      expect(collectPayloads([batch], OTHER.channel)).toEqual([Uint8Array.of(11 + index)]);
    });
  });

  it('should defer later bundles until the fragmented frame completes', () => {
    const egress = new Egress();
    const large = new Uint8Array(150_000).fill(2);

    write(egress, ROUTE, Uint8Array.of(1), undefined, Bundle.createWithKey(1));
    write(egress, ROUTE, large, undefined, Bundle.createWithKey(2));
    write(egress, ROUTE, Uint8Array.of(3), undefined, Bundle.createWithKey(3));

    const first: Uint8Array[] = [];

    egress.flush((batch) => first.push(batch));
    expect(first).toHaveLength(2);
    expect(egress.isEmpty).toBe(false);
    expect(collectPayloads([...first, ...flushAll(egress)], ROUTE.channel)).toEqual([
      Uint8Array.of(1),
      large,
      Uint8Array.of(3)
    ]);
  });

  it('should defer writes to a previous bundle until the next flush', () => {
    const egress = new Egress();

    write(egress, ROUTE, Uint8Array.of(1));
    write(egress, ROUTE, Uint8Array.of(2), undefined, Bundle.createWithKey(1));
    write(egress, ROUTE, Uint8Array.of(3));

    const first: Uint8Array[] = [];
    const second: Uint8Array[] = [];

    egress.flush((batch) => first.push(batch));
    egress.flush((batch) => second.push(batch));
    expect(first).toHaveLength(2);
    expect(collectPayloads(first, ROUTE.channel)).toEqual([Uint8Array.of(1), Uint8Array.of(2)]);
    expect(collectPayloads(second, ROUTE.channel)).toEqual([Uint8Array.of(3)]);
    expect(egress.isEmpty).toBe(true);
  });

  it('should preserve channel order across a discard', () => {
    const egress = new Egress();

    write(egress, ROUTE, Uint8Array.of(1));
    write(egress, OTHER, Uint8Array.of(2));
    egress.begin(ROUTE, Bundle.COMMON, 0, Infinity, 0).writeRawFrame(0, Uint8Array.of(3));
    egress.discardFrame();
    egress.discardFrame();
    write(egress, ROUTE, Uint8Array.of(4));
    write(egress, OTHER, Uint8Array.of(5));

    const sentBatches = flushAll(egress);

    expect(collectPayloads(sentBatches, ROUTE.channel)).toEqual([Uint8Array.of(1), Uint8Array.of(4)]);
    expect(collectPayloads(sentBatches, OTHER.channel)).toEqual([Uint8Array.of(2), Uint8Array.of(5)]);
  });

  it('should resolve the peer for each write after a flush', () => {
    const egress = new Egress();
    const route = { ...ROUTE };

    write(egress, route, Uint8Array.of(1));
    flushAll(egress);
    route.channel = OTHER.channel;
    write(egress, route, Uint8Array.of(2));
    expect(egress.hasOutput(ROUTE.channel * 2 + ROUTE.from)).toBe(false);
    expect(egress.hasOutput(route.channel * 2 + route.from)).toBe(true);
  });

  it('should reset the open frame and reuse the channel after clear', () => {
    const egress = new Egress();

    write(egress, ROUTE, Uint8Array.of(1));
    egress.begin(ROUTE, Bundle.COMMON, 0, Infinity, 0).writeRawFrame(0, Uint8Array.of(2));
    egress.clear();
    expect(egress.isEncoding).toBe(false);
    expect(egress.commitFrame()).toBe(false);
    write(egress, ROUTE, Uint8Array.of(3));
    expect(egress.hasOutput(ROUTE.channel * 2 + ROUTE.from)).toBe(true);
    expect(collectPayloads(flushAll(egress))).toEqual([Uint8Array.of(3)]);
  });
});
