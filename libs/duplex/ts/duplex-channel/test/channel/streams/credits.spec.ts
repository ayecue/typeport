import { FrameKind } from '@typeport/duplex-core/wire';
import { describe, expect, it } from 'vitest';

import { CreditFrame } from '../../../src/output/exchange/credit.js';
import { CreditQueue } from '../../../src/output/exchange/credits.js';

describe('CreditQueue', () => {
  it('should stay bounded and preserve FIFO order under sustained turnover with a live credit', () => {
    const queue = new CreditQueue();
    const lifetime = { isActive: true };

    queue.add(new CreditFrame(FrameKind.ResponseCredit, 0, 1, lifetime));

    const iterations = 100_000;

    for (let id = 1; id <= iterations; id++) {
      queue.add(new CreditFrame(FrameKind.ResponseCredit, id, 2, lifetime));
      queue.add(new CreditFrame(FrameKind.ResponseCredit, id, 3, lifetime));

      const shifted = queue.shift();

      if (id === 1) {
        expect(shifted?.exchangeId).toBe(0);
      } else {
        expect(shifted?.exchangeId).toBe(id - 1);
        expect(shifted?.count).toBe(5);
      }
    }

    const last = queue.shift();

    expect(last?.exchangeId).toBe(iterations);
    expect(last?.count).toBe(5);
    expect(queue.size).toBe(0);
    expect(queue.capacity).toBe(16);
    expect(queue.shift()).toBeUndefined();
  });

  it('should compact tombstones under sustained add and discard turnover', () => {
    const queue = new CreditQueue();
    const lifetime = { isActive: true };

    queue.add(new CreditFrame(FrameKind.ResponseCredit, 0, 1, lifetime));

    for (let id = 1; id <= 50_000; id++) {
      queue.add(new CreditFrame(FrameKind.ResponseCredit, id, 1, lifetime));
      queue.discard(id);
    }

    expect(queue.size).toBe(1);
    expect(queue.capacity).toBe(16);
    expect(queue.shift()?.exchangeId).toBe(0);
    expect(queue.size).toBe(0);
  });

  it('should preserve full u32 exchange IDs and FIFO order for large IDs', () => {
    const queue = new CreditQueue();
    const lifetime = { isActive: true };
    const start = 2 ** 31;
    const count = 4096;

    for (let offset = 0; offset < count; offset++) {
      queue.add(new CreditFrame(FrameKind.MessageCredit, start + offset, 2, lifetime));
      queue.add(new CreditFrame(FrameKind.MessageCredit, start + offset, 3, lifetime));
    }

    queue.add(new CreditFrame(FrameKind.MessageCredit, 0xffff_fffe, 7, lifetime));
    queue.add(new CreditFrame(FrameKind.MessageCredit, 0xffff_ffff, 9, lifetime));
    queue.discard(0xffff_fffe);

    expect(queue.size).toBe(count + 1);

    for (let offset = 0; offset < count; offset++) {
      const frame = queue.shift();

      expect(frame?.exchangeId).toBe(start + offset);
      expect(frame?.count).toBe(5);
    }

    const maxFrame = queue.shift();

    expect(maxFrame?.exchangeId).toBe(0xffff_ffff);
    expect(maxFrame?.count).toBe(9);
    expect(queue.size).toBe(0);
  });
});
