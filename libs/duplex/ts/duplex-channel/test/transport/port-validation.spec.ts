import { Relay } from '@typeport/duplex-relay';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { PortDriver } from '@typeport/duplex-transport-worker';
import { providerWorkerAttachment } from '@typeport/duplex-provider-driver-worker';
import { ChannelError, Submission } from '@typeport/duplex-transport';
import { CORE, ErrorCode, Role } from '@typeport/duplex-core';
import { BATCH_RECEIVE_TAG, PORT_DISCONNECT_TAG } from '@typeport/duplex-local-messaging';
import { Calculation } from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  CONNECTION,
  MemoryDriver,
  restoreMocksAndTimers,
  waitForSettlement,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { encodeFrame, encodeSlices } from '@typeport/duplex-test-support/harness/frames';
import { createObserver } from '@typeport/duplex-test-support/harness/tracking';
import { Event } from '@typeport/duplex-test-support/fixtures/tracking.client';
import { createMalformedAckFrame, createSingleSliceBatch } from '../support/transport/batches.js';
import { createGaugeReader } from '../support/transport/output.js';

describe('relay port validation', () => {
  beforeEach(zeroRandomValues);

  afterEach(restoreMocksAndTimers);

  describe('port shutdown reason validation', () => {
    it.each([
      {
        label: 'known reason without pending batch',
        payload: [PORT_DISCONNECT_TAG, ErrorCode.Panic],
        expected: ErrorCode.Panic,
        pending: false
      },
      {
        label: 'known reason with pending batch',
        payload: [PORT_DISCONNECT_TAG, ErrorCode.Panic],
        expected: ErrorCode.Panic,
        pending: true
      },
      {
        label: 'missing reason without pending batch',
        payload: [PORT_DISCONNECT_TAG],
        expected: ErrorCode.ConnectionLoss,
        pending: false
      },
      {
        label: 'missing reason with pending batch',
        payload: [PORT_DISCONNECT_TAG],
        expected: ErrorCode.ConnectionLoss,
        pending: true
      },
      {
        label: 'unknown integer reason',
        payload: [PORT_DISCONNECT_TAG, 999],
        expected: ErrorCode.ConnectionLoss,
        pending: false
      },
      {
        label: 'non-integer reason',
        payload: [PORT_DISCONNECT_TAG, 1.5],
        expected: ErrorCode.ConnectionLoss,
        pending: true
      },
      {
        label: 'non-numeric reason',
        payload: [PORT_DISCONNECT_TAG, 'bad'],
        expected: ErrorCode.ConnectionLoss,
        pending: false
      }
    ])('should parse port driver disconnect reason ($label)', async ({ payload, expected, pending }) => {
      const { port1, port2 } = new MessageChannel();
      const driver = new PortDriver(port1, [providerWorkerAttachment]);
      const transport = startTransport(driver);
      const relay = Relay.attach(transport, Calculation.channelId, Role.Provider);

      try {
        let drainResult: Promise<unknown> | undefined;

        if (pending) {
          relay.port.postMessage(
            createSingleSliceBatch(Role.Provider, CONNECTION, encodeFrame({ kind: FrameKind.Ping }))
          );
          await vi.waitFor(() => expect(driver.isWritable).toBe(false));
          drainResult = transport.drain().catch((error: unknown) => error);
        }

        port2.postMessage(payload);
        await vi.waitFor(() => expect(transport.endReason).toBe(expected));
        if (drainResult !== undefined)
          await expect(drainResult).resolves.toEqual(ChannelError.createChannelEnd(expected));
      } finally {
        relay.close(ErrorCode.ClosedChannel);
        relay.port.close();
        port1.close();
        port2.close();
      }
    });

    it.each([
      {
        label: 'known reason without pending batch',
        payload: [PORT_DISCONNECT_TAG, ErrorCode.Panic],
        expected: ErrorCode.Panic,
        pending: false
      },
      {
        label: 'known reason with pending batch',
        payload: [PORT_DISCONNECT_TAG, ErrorCode.Panic],
        expected: ErrorCode.Panic,
        pending: true
      },
      {
        label: 'missing reason without pending batch',
        payload: [PORT_DISCONNECT_TAG],
        expected: ErrorCode.ConnectionLoss,
        pending: false
      },
      {
        label: 'missing reason with pending batch',
        payload: [PORT_DISCONNECT_TAG],
        expected: ErrorCode.ConnectionLoss,
        pending: true
      },
      {
        label: 'unknown integer reason with pending batch',
        payload: [PORT_DISCONNECT_TAG, 999],
        expected: ErrorCode.ConnectionLoss,
        pending: true
      },
      {
        label: 'non-integer reason without pending batch',
        payload: [PORT_DISCONNECT_TAG, Number.NaN],
        expected: ErrorCode.ConnectionLoss,
        pending: false
      }
    ])(
      'should propagate validated disconnect reason from port to network ($label)',
      async ({ payload, expected, pending }) => {
        const driver = new MemoryDriver();
        const submit = driver.submit.bind(driver);
        let holdPending = false;

        vi.spyOn(driver, 'submit').mockImplementation((batch, sequence) => {
          const outcome = submit(batch, sequence);

          return holdPending ? Submission.PENDING : outcome;
        });

        const transport = startTransport(driver);
        const relay = Relay.attach(transport, Calculation.channelId, Role.Provider);
        const events: unknown[] = [];

        relay.port.onmessage = ({ data }) => events.push(data);
        try {
          relay.port.postMessage(
            createSingleSliceBatch(Role.Provider, CONNECTION, encodeFrame({ kind: FrameKind.Ping }))
          );
          await vi.waitFor(() => expect(events).toEqual([BATCH_RECEIVE_TAG]));
          driver.take();
          events.length = 0;

          if (pending) {
            holdPending = true;
            relay.port.postMessage(
              createSingleSliceBatch(Role.Provider, CONNECTION, encodeFrame({ kind: FrameKind.Pong }))
            );
            await vi.waitFor(() => expect(driver.postedBatches).toHaveLength(1));
          }

          relay.port.postMessage(payload);
          if (pending) {
            await waitForSettlement();
            expect(driver.postedBatches).toHaveLength(1);
            holdPending = false;
            driver.completeWrite();
          }

          await vi.waitFor(() =>
            expect(driver.take().flatMap((batch) => batch.frames)).toEqual([
              ...(pending ? [{ kind: FrameKind.Pong }] : []),
              { kind: FrameKind.Close, reason: expected }
            ])
          );
        } finally {
          relay.port.close();
          driver.disconnect();
        }
      }
    );
  });

  describe('local relay prevalidation and binary headers', () => {
    it('should reject malformed port batch before mutating aliases connection or output', async () => {
      const { transport, driver, observer } = await createObserver();
      const relay = Relay.attach(transport, Calculation.channelId, Role.Provider);
      const events: unknown[] = [];

      relay.port.onmessage = ({ data }) => events.push(data);
      try {
        relay.port.postMessage(
          createSingleSliceBatch(Role.Provider, CONNECTION, encodeFrame({ kind: FrameKind.Ping }))
        );
        await vi.waitFor(() => expect(events).toEqual([BATCH_RECEIVE_TAG]));
        driver.take();
        events.length = 0;

        // Slice 1 has a valid alias announcement + Ack for connection 42; slice 2 is truncated.
        const version = Calculation.version;
        const ackFrame = encodeFrame({
          kind: FrameKind.Ack,
          id: 1,
          connection: 42,
          core: CORE,
          protocol: version,
          fingerprint: Calculation.versions[version.minor]!.fingerprint,
          deprecation: null,
          payload: new Uint8Array(0)
        });

        const full = encodeSlices([
          {
            alias: 1,
            route: { from: Role.Provider, channel: Calculation.channelId, connection: undefined },
            bytes: ackFrame
          },
          { alias: 1, bytes: encodeFrame({ kind: FrameKind.Pong }) }
        ]);
        const truncated = full.subarray(0, full.length - 1);

        relay.port.postMessage(truncated);
        await vi.waitFor(() => expect(events).toEqual([[PORT_DISCONNECT_TAG, ErrorCode.MalformedMessage]]));

        // No prefix Ack slice emitted; only the Close using the original connection (1), not 42.
        const sent = driver.take();

        expect(sent).toEqual([
          {
            channel: Calculation.channelId,
            from: Role.Provider,
            connection: CONNECTION,
            frames: [{ kind: FrameKind.Close, reason: ErrorCode.MalformedMessage }]
          }
        ]);

        expect(transport.endReason).toBeUndefined();
        observer.sendPrompt(new Event({ text: 'sibling alive' }));
        expect(driver.take().flatMap((batch) => batch.frames)).toHaveLength(1);
      } finally {
        relay.port.close();
        driver.disconnect();
      }
    });

    it('should ignore unrelated port messages and reject invalid binary headers', async () => {
      for (const badHeader of [new Uint8Array(0), Uint8Array.of(CORE.major, 0, 0, 0, 0), new ArrayBuffer(2)]) {
        const driver = new MemoryDriver();
        const transport = startTransport(driver);
        const relay = Relay.attach(transport, Calculation.channelId, Role.Provider);
        const events: unknown[] = [];

        relay.port.onmessage = ({ data }) => events.push(data);
        try {
          relay.port.postMessage('unrelated');
          relay.port.postMessage({ notice: true });
          await waitForSettlement();
          expect(events).toEqual([]);
          expect(driver.postedBatches).toHaveLength(0);

          relay.port.postMessage(
            createSingleSliceBatch(Role.Provider, CONNECTION, encodeFrame({ kind: FrameKind.Ping }))
          );
          await vi.waitFor(() => expect(events).toEqual([BATCH_RECEIVE_TAG]));
          driver.take();
          events.length = 0;

          relay.port.postMessage(badHeader);
          await vi.waitFor(() => expect(events).toEqual([[PORT_DISCONNECT_TAG, ErrorCode.MalformedMessage]]));
          expect(driver.take()).toEqual([
            {
              channel: Calculation.channelId,
              from: Role.Provider,
              connection: CONNECTION,
              frames: [{ kind: FrameKind.Close, reason: ErrorCode.MalformedMessage }]
            }
          ]);
        } finally {
          relay.port.close();
          driver.disconnect();
        }
      }
    });
  });

  it.each([
    { kind: FrameKind.Pong },
    { kind: FrameKind.Close, reason: ErrorCode.Denial },
    {
      kind: FrameKind.Ack,
      id: 1,
      connection: 42,
      core: CORE,
      protocol: Calculation.version,
      fingerprint: Calculation.versions[Calculation.version.minor]!.fingerprint,
      deprecation: null,
      payload: new Uint8Array(0)
    }
  ] as const)('should close only the overloaded relay when a driver ignores pause ($kind)', async (extra) => {
    const { transport, driver, observer } = await createObserver();
    const pause = vi.spyOn(driver, 'pause');
    const resume = vi.spyOn(driver, 'resume');
    const relay = Relay.attach(transport, Calculation.channelId, Role.Provider);
    const events: unknown[] = [];

    relay.port.onmessage = ({ data }) => events.push(data);
    try {
      const first = createSingleSliceBatch(Role.Client, CONNECTION, encodeFrame({ kind: FrameKind.Ping }));

      driver.dispatch(first);
      expect(pause).toHaveBeenCalledOnce();
      driver.deliver(Role.Provider, CONNECTION, extra);
      await vi.waitFor(() => expect(events).toEqual([first, [PORT_DISCONNECT_TAG, ErrorCode.Overload]]));
      expect(resume).toHaveBeenCalledOnce();
      expect(transport.endReason).toBeUndefined();
      expect(driver.take()).toEqual([
        {
          channel: Calculation.channelId,
          from: Role.Provider,
          connection: CONNECTION,
          frames: [{ kind: FrameKind.Close, reason: ErrorCode.Overload }]
        }
      ]);
      observer.sendPrompt(new Event({ text: 'sibling alive' }));
      expect(driver.take().flatMap((batch) => batch.frames)).toHaveLength(1);
    } finally {
      relay.port.close();
      driver.disconnect();
    }
  });

  describe('malformed Ack body tracking in both directions', () => {
    it('should ignore unreadable ack body for tracking and forward raw frame port to network', async () => {
      const driver = new MemoryDriver();
      const transport = startTransport(driver);
      const relay = Relay.attach(transport, Calculation.channelId, Role.Provider);
      const events: unknown[] = [];

      relay.port.onmessage = ({ data }) => events.push(data);
      try {
        relay.port.postMessage(
          createSingleSliceBatch(Role.Provider, CONNECTION, encodeFrame({ kind: FrameKind.Ping }))
        );
        await vi.waitFor(() => expect(events).toEqual([BATCH_RECEIVE_TAG]));
        driver.take();
        events.length = 0;

        relay.port.postMessage(createSingleSliceBatch(Role.Provider, undefined, createMalformedAckFrame()));
        await vi.waitFor(() => expect(events).toEqual([BATCH_RECEIVE_TAG]));
        expect(driver.postedBatches).toHaveLength(1);
        driver.postedBatches.length = 0;

        relay.close(ErrorCode.Panic);
        await transport.drain();
        expect(driver.take()).toEqual([
          {
            channel: Calculation.channelId,
            from: Role.Provider,
            connection: CONNECTION,
            frames: [{ kind: FrameKind.Close, reason: ErrorCode.Panic }]
          }
        ]);
      } finally {
        relay.port.close();
        driver.disconnect();
      }
    });

    it('should ignore unreadable ack body for tracking and forward raw frame network to port', async () => {
      const driver = new MemoryDriver();
      const transport = startTransport(driver);
      const relay = Relay.attach(transport, Calculation.channelId, Role.Provider);
      const received: unknown[] = [];

      relay.port.onmessage = ({ data }) => {
        received.push(data);
        if (!(data instanceof Uint8Array)) return;
        relay.port.postMessage(BATCH_RECEIVE_TAG);
      };

      try {
        driver.dispatch(createSingleSliceBatch(Role.Client, CONNECTION, encodeFrame({ kind: FrameKind.Ping })));
        await vi.waitFor(() => expect(received).toHaveLength(1));

        expect(() =>
          driver.dispatch(createSingleSliceBatch(Role.Client, undefined, createMalformedAckFrame()))
        ).not.toThrow();
        await vi.waitFor(() => expect(received).toHaveLength(2));

        relay.close(ErrorCode.Panic);
        await transport.drain();
        expect(driver.take()).toEqual([
          {
            channel: Calculation.channelId,
            from: Role.Provider,
            connection: CONNECTION,
            frames: [{ kind: FrameKind.Close, reason: ErrorCode.Panic }]
          }
        ]);
      } finally {
        relay.port.close();
        driver.disconnect();
      }
    });
  });

  describe('relay teardown and idle port receipts', () => {
    it.each([
      { label: 'empty driver bytes', queuedBytes: 0 },
      { label: 'full driver bytes', queuedBytes: 16 << 20 }
    ])(
      'should leave writer idle when reentrant get queued bytes disconnects during relay forward ($label)',
      async ({ queuedBytes }) => {
        const driver = new MemoryDriver();
        const { metrics, readGauges } = createGaugeReader();
        const transport = startTransport(driver, { metrics });
        const relay = Relay.attach(transport, Calculation.channelId, Role.Provider);
        let shouldDisconnect = true;

        driver.getQueuedBytes = () => {
          if (shouldDisconnect) {
            shouldDisconnect = false;
            driver.disconnect();
          }

          return queuedBytes;
        };

        try {
          relay.port.postMessage(
            createSingleSliceBatch(Role.Provider, CONNECTION, encodeFrame({ kind: FrameKind.Ping }))
          );
          await vi.waitFor(() => expect(transport.endReason).toBe(ErrorCode.ConnectionLoss));
          await waitForSettlement();
          expect(readGauges()).toMatchObject({
            orderedBytes: 0,
            reservedBytes: 0,
            pendingStrategyBytes: 0,
            submittedRecordPending: false,
            waitingForCapacity: false
          });
          expect(driver.postedBatches).toHaveLength(0);
        } finally {
          relay.port.close();
        }
      }
    );

    it('should ignore stray batch received on idle port driver', async () => {
      const { port1, port2 } = new MessageChannel();
      const driver = new PortDriver(port1, [providerWorkerAttachment]);
      const resumeWrites = vi.fn();
      const completeWrite = vi.fn();
      const close = driver.open({
        receive() {},
        handleDisconnect() {},
        resumeWrites,
        completeWrite
      });

      try {
        port2.postMessage(BATCH_RECEIVE_TAG);
        await waitForSettlement();
        expect(resumeWrites).not.toHaveBeenCalled();
        expect(completeWrite).not.toHaveBeenCalled();

        driver.submit(Uint8Array.of(1, 2), 7);
        port2.postMessage(BATCH_RECEIVE_TAG);
        await vi.waitFor(() => expect(completeWrite).toHaveBeenCalledWith(7));
        expect(resumeWrites).not.toHaveBeenCalled();

        port2.postMessage(BATCH_RECEIVE_TAG);
        await waitForSettlement();
        expect(completeWrite).toHaveBeenCalledTimes(1);
        expect(resumeWrites).not.toHaveBeenCalled();
      } finally {
        close();
        port1.close();
        port2.close();
      }
    });
  });
});
