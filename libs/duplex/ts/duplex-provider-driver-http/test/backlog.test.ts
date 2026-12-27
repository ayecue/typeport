import { describe, expect, it } from 'vitest';

import { Backlog } from '../src/session/backlog.js';
import { collect } from './support/session.js';

describe('Backlog', () => {
  it('should retain batches until client acknowledgement', () => {
    const backlog = new Backlog(1024);

    for (const byte of [1, 2, 3]) expect(backlog.push(Uint8Array.of(byte))).toBe(true);
    expect(backlog.acknowledge(1n)).toBe(true);
    expect(backlog.acknowledge(1n)).toBe(false);
    expect(collect(backlog)).toEqual([
      [2n, [2]],
      [3n, [3]]
    ]);
    expect(collect(backlog, 2n)).toEqual([[3n, [3]]]);
    expect(collect(backlog, 3n)).toEqual([]);
  });

  it('should track outstanding bytes until handoff and retained bytes until ack', () => {
    const backlog = new Backlog(10);

    backlog.push(Uint8Array.of(1, 2, 3));
    expect(backlog.outstandingBytes).toBe(5);
    expect(backlog.recordHandoff(1n)).toBe(true);
    expect(backlog.recordHandoff(1n)).toBe(false);
    expect(backlog.outstandingBytes).toBe(0);
    expect(backlog.capacity).toEqual({ available: 3, limit: 8 });
    expect(collect(backlog)).toEqual([[1n, [1, 2, 3]]]);
    backlog.acknowledge(1n);
    expect(backlog.capacity).toEqual({ available: 8, limit: 8 });
  });

  it('should accept exact capacity without retaining rejected batches', () => {
    const backlog = new Backlog(300);

    backlog.push(new Uint8Array(20));

    const { available } = backlog.capacity!;

    expect(backlog.push(new Uint8Array(available + 1))).toBe(false);
    expect(backlog.lastSequence).toBe(1n);
    expect(backlog.push(new Uint8Array(available))).toBe(true);
    expect(backlog.capacity!.available).toBe(0);
    expect(backlog.push(Uint8Array.of(1))).toBe(false);
  });

  it('should stop before sequence number reuse', () => {
    const MAX_SEQUENCE = 0xffff_ffff_ffff_ffffn;
    const backlog = new Backlog(64, MAX_SEQUENCE - 1n);

    expect(backlog.push(Uint8Array.of(42))).toBe(true);
    expect(collect(backlog, MAX_SEQUENCE - 1n)).toEqual([[MAX_SEQUENCE, [42]]]);
    backlog.acknowledge(MAX_SEQUENCE);
    expect(backlog.capacity).toBeUndefined();
    expect(backlog.push(Uint8Array.of(43))).toBe(false);
  });

  it('should match a batch queue across operation orders', () => {
    const backlog = new Backlog(2048);
    const queue: [bigint, number[]][] = [];
    let state = 1;
    let last = 0n;

    const next = (limit: number): number => (state = (state * 48_271) % 0x7fff_ffff) % limit;

    for (let step = 0; step < 6_000; step++) {
      if (next(5) < 3) {
        const batch = Uint8Array.from({ length: 1 + next(200) }, () => next(256));
        const fits = batch.byteLength <= backlog.capacity!.available;

        expect(backlog.push(batch)).toBe(fits);
        if (fits) queue.push([++last, [...batch]]);
      } else if (queue.length > 0) {
        const count = next(queue.length + 1);

        if (count > 0) backlog.acknowledge(queue.splice(0, count).at(-1)![0]);
      }

      expect(backlog.lastSequence).toBe(last);
      if (step % 10 !== 0) continue;
      expect(collect(backlog)).toEqual(queue);
    }
  });
});
