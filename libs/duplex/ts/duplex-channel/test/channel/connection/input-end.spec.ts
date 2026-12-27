import { SampleState, getTransportMetrics } from '@typeport/duplex-metrics-transport';
import { LogEventKind, takeLogReader } from '@typeport/duplex-event-log';
import { once } from 'node:events';
import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { UserRouter } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { Confirm } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  CONNECTION,
  logFrame,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { createEndedStream, createStream } from '../../support/connection/input-end.js';
import { PEER_CLOSE } from '../../support/connection/lifecycle.js';
import { encodeFrame, encodeHex, writeToHex } from '@typeport/duplex-test-support/harness/frames';
import { createNotificationSequence, progressFrame } from '../../support/order.js';

beforeEach(zeroRandomValues);
afterEach(restoreMocksAndTimers);

describe('stream input end', () => {
  it('should release a sibling fragment and dispatch the reply before peer close', async () => {
    const { input, scheduler, transport, calculator, user, events, write } = createStream();
    const metrics = getTransportMetrics(transport)!;
    const log = takeLogReader(transport)!;
    const response = calculator.send(new Confirm({ question: 'received?' })).catch((error: unknown) => error);
    const fragment = encodeFrame(progressFrame()).subarray(0, -1);

    scheduler.drainDeferred();
    write(Role.Provider, CONNECTION, { kind: FrameKind.Fragment, ends: false, bytes: encodeHex(fragment) });
    write(
      Role.Client,
      CONNECTION,
      logFrame('first'),
      {
        kind: FrameKind.ResponseEnd,
        id: 0,
        body: writeToHex((writer) => Confirm.writeResponseEnd(writer, true))
      },
      logFrame('second'),
      PEER_CLOSE
    );
    write(Role.Client, NO_CONNECTION, open(2));
    expect(events).toEqual([]);
    expect(metrics.read().readyDispatchWork).toBe(0);
    await expect(calculator.send(new Confirm({ question: 'late?' }))).rejects.toEqual(
      ChannelError.createChannelEnd(ErrorCode.Denial)
    );

    const end = once(input, 'end');

    input.end();
    await end;
    expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
    expect(user.closeReason).toBe(ErrorCode.ConnectionLoss);
    expect(events).toEqual([]);
    expect(log.endDetails?.reason).toBe(ErrorCode.ConnectionLoss);
    expect(metrics.read()).toMatchObject({
      state: SampleState.EndTransition,
      attachedChannels: 2,
      readyDispatchWork: 0
    });
    scheduler.drainDeferred();
    expect(events).toEqual(['first']);
    scheduler.runCycle();
    expect(events).toEqual(['first', 'second']);
    await expect(response).resolves.toBe(true);
    scheduler.runCycle();
    expect(events).toEqual(['first', 'second', ErrorCode.Denial, ErrorCode.ConnectionLoss]);
    expect(metrics.read()).toMatchObject({ state: SampleState.End, attachedChannels: 2, readyDispatchWork: 0 });
    expect(log.read().at(-1)?.kind).toBe(LogEventKind.TransportError);
  });

  it.each([true, false])('should preserve client work only for a matching close %s', async (matches) => {
    const { input, scheduler, user, write } = createStream();
    let count = 0;

    user.use(
      new (class extends UserRouter {
        override handleProgress(): void {
          count++;
        }
      })()
    );
    write(Role.Provider, CONNECTION, ...createNotificationSequence(1025));
    write(Role.Provider, matches ? CONNECTION : CONNECTION + 1, PEER_CLOSE);

    const end = once(input, 'end');

    input.end();
    await end;
    expect(count).toBe(0);
    scheduler.drainDeferred();
    expect(count).toBe(matches ? 1024 : 0);
    scheduler.runCycle();
    expect(count).toBe(matches ? 1025 : 0);
    expect(user.closeReason).toBe(matches ? ErrorCode.Denial : ErrorCode.ConnectionLoss);
  });

  it.each([
    { operation: 'send', matches: true },
    { operation: 'sendAll', matches: true },
    { operation: 'end', matches: true },
    { operation: 'send', matches: false },
    { operation: 'sendAll', matches: false },
    { operation: 'end', matches: false }
  ] as const)(
    'should report a matching close to stream writes ($operation, $matches)',
    async ({ operation, matches }) => {
      const { scheduler, transport, user, stream, outcome } = await createEndedStream(
        matches ? CONNECTION : CONNECTION + 1
      );
      const reason = matches ? ErrorCode.Denial : ErrorCode.ConnectionLoss;
      const error = ChannelError.createChannelEnd(reason);
      const write = { send: () => stream.send(1n), sendAll: () => stream.sendAll([1n, 2n]), end: () => stream.end() }[
        operation
      ];

      expect(transport.endReason).toBe(ErrorCode.ConnectionLoss);
      await expect(write()).rejects.toEqual(error);
      expect(user.closeReason).toBe(matches ? undefined : ErrorCode.ConnectionLoss);
      scheduler.drainDeferred();
      scheduler.runCycle();
      expect(user.closeReason).toBe(reason);
      await expect(outcome).resolves.toEqual(error);
    }
  );

  it.each(['eof', 'read error', 'partial header', 'partial body', 'local close'])(
    'should respect the dispatch budget at input end %s',
    async (ending) => {
      const { input, scheduler, transport, calculator, events, write } = createStream();

      write(Role.Client, CONNECTION, logFrame('first'), logFrame('second'), PEER_CLOSE);
      expect(events).toEqual(['first']);
      if (ending === 'read error') input.emit('error', new Error('read failed'));
      else {
        const end = once(input, 'end');

        if (ending === 'partial header') input.write(Buffer.from([0x80]));
        if (ending === 'partial body') input.write(Buffer.from([2, 1]));
        input.end();
        await end;
      }

      if (ending === 'local close') calculator.close();

      const beforeTurn = [...events];

      scheduler.drainDeferred();
      scheduler.runCycle();
      scheduler.runCycle();
      expect(getTransportMetrics(transport)!.read().state).toBe(SampleState.End);
      if (ending === 'eof') {
        expect(beforeTurn).toEqual(['first']);
        expect(events).toEqual(['first', 'second', ErrorCode.Denial, ErrorCode.ConnectionLoss]);
      } else {
        const reason = ending === 'local close' ? ErrorCode.ClosedChannel : ErrorCode.ConnectionLoss;

        expect(beforeTurn).toEqual(['first', reason]);
        expect(events).toEqual(beforeTurn);
      }
    }
  );
});
