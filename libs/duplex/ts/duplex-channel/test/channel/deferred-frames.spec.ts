import { describe, expect, it } from 'vitest';

import { CancelFrame } from '../../src/output/exchange/cancel.js';
import { CreditFrame } from '../../src/output/exchange/credit.js';
import { ExchangeFrameQueue } from '../../src/output/exchange/queue.js';
import { RejectionFrame } from '../../src/output/exchange/rejection.js';
import { ErrorCode } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';

describe('deferred control frames', () => {
  it('should limit only rejections that need deferral', () => {
    const queue = new ExchangeFrameQueue(0);
    const lifetime = { isActive: true };
    const credit = new CreditFrame(FrameKind.MessageCredit, 1, 2, lifetime);
    const cancellation = new CancelFrame(1, lifetime);

    expect(new RejectionFrame(2, ErrorCode.Overload, undefined).defer(queue)).toBe(false);
    expect(cancellation.defer(queue)).toBe(true);
    expect(credit.defer(queue)).toBe(true);
    expect(queue.shift()).toStrictEqual(credit);
    expect(queue.shift()).toBe(cancellation);
    expect(queue.size).toBe(0);
  });

  it('should preserve order and combined grants across partial drains, cancellation, ID reuse and disconnects', () => {
    const queue = new ExchangeFrameQueue(4);
    const lifetime = { isActive: true };
    const pending: (CreditFrame | CancelFrame | RejectionFrame)[] = [];
    let seed = 0x7abcd;
    const random = (limit: number) => {
      seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0;

      return Math.floor((seed / 2 ** 32) * limit);
    };

    const drain = (count: number) => {
      for (let i = 0; i < count; i++) expect(queue.shift()).toStrictEqual(pending.shift());
    };

    const rank = (frame: (typeof pending)[number]) => {
      if (frame instanceof CreditFrame) return frame.kind === FrameKind.ResponseCredit ? 0 : 1;

      return frame instanceof CancelFrame ? 2 : 3;
    };

    for (let step = 0; step < 10000; step++) {
      const id = random(32);
      const kind = random(2) === 0 ? FrameKind.MessageCredit : FrameKind.ResponseCredit;
      const index = pending.findIndex(
        (frame) => frame instanceof CreditFrame && frame.kind === kind && frame.exchangeId === id
      );
      const operation = random(100);

      if (operation < 48) {
        const count = random(64) + 1;
        const frame = new CreditFrame(kind, id, count, lifetime);

        queue.addCredit(frame);
        if (index === -1) pending.push(frame);
        else pending[index] = new CreditFrame(kind, id, (pending[index] as CreditFrame).count + count, lifetime);
      } else if (operation < 66) {
        queue.discardCredit(kind, id);
        if (index >= 0) pending.splice(index, 1);
      } else if (operation < 72) {
        const cancel = new CancelFrame(id, lifetime);

        queue.addCancellation(cancel);
        pending.push(cancel);
      } else if (operation < 82) {
        const rejection = new RejectionFrame(id, ErrorCode.Overload, undefined);

        const hasRoom = pending.filter((item) => item instanceof RejectionFrame).length < 4;

        expect(rejection.defer(queue)).toBe(hasRoom);
        if (hasRoom) pending.push(rejection);
      } else if (operation < 99) drain(random(5) + 1);
      else {
        queue.clear();
        pending.length = 0;
      }

      pending.sort((a, b) => rank(a) - rank(b));
      expect(queue.size).toBe(pending.length);
    }

    drain(pending.length + 1);
  });
});
