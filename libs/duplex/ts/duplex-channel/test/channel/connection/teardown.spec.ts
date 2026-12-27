import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { captureReportedErrors } from '@typeport/duplex-test-support/harness/reported-errors';
import { Confirm, Sum } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import {
  addFrame,
  CONNECTION,
  createConnectedProvider,
  createProgress,
  Delayer,
  HEALTH_CHECK,
  Logger,
  logFrame,
  NO_CONNECTION,
  open,
  restoreMocksAndTimers,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { PEER_CLOSE, recordEvents } from '../../support/connection/lifecycle.js';
import {
  createTeardownProvider,
  flush,
  interruptTeardown,
  oldEnd,
  sumFrame,
  takeFrames
} from '../../support/connection/teardown.js';
import { encodeBody, encodeFrame, encodeHex } from '@typeport/duplex-test-support/harness/frames';
import { FullBatch } from '../../support/full-batch.js';
import { Counter } from '../../support/streams.js';

describe('session teardown', () => {
  beforeEach(() => {
    zeroRandomValues();
    vi.useFakeTimers();
  });

  afterEach(restoreMocksAndTimers);

  describe.each([{ step: 'release' }, { step: 'abort' }])(
    'a session that begins during teardown ($step)',
    ({ step }) => {
      it('should keep its requests', async () => {
        const { driver, calculator } = await createTeardownProvider();
        const delayer = new Delayer();
        const events = recordEvents(calculator);

        calculator.use(delayer);
        driver.deliver(Role.Provider, CONNECTION, addFrame(1, 1n, 1n), addFrame(2, 1n, 1n));

        const oldConfirmation = calculator.send(new Confirm({ question: 'old?' }));
        const oldOutcome = expect(oldConfirmation).rejects.toEqual(oldEnd());
        let nextConfirmation: Promise<boolean> | undefined;
        let abortedAtInterrupt: boolean[] | undefined;

        await flush();
        driver.take();
        interruptTeardown(step, calculator, delayer, () => {
          abortedAtInterrupt = delayer.delayedRequests.map(({ signal }) => signal.aborted);
          driver.deliver(Role.Provider, NO_CONNECTION, open(8));
          driver.deliver(Role.Provider, CONNECTION, addFrame(1, 2n, 2n));
          nextConfirmation = calculator.send(new Confirm({ question: 'next?' }));
        });
        driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
        await flush();
        await oldOutcome;
        expect(abortedAtInterrupt).toEqual([step === 'abort', false]);
        expect(events).toEqual(['close:Denial', 'ack']);
        expect(calculator.connection).toBe(CONNECTION);

        const [first, second, next] = delayer.delayedRequests;

        expect([first!.signal.aborted, second!.signal.aborted, next!.signal.aborted]).toEqual([true, true, false]);
        next!.respond(4n);
        driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.ResponseEnd, id: 0, body: '01' });
        await expect(nextConfirmation).resolves.toBe(true);
        await flush();
        expect(takeFrames(driver).map(({ kind }) => FrameKind[kind])).toEqual(['Ack', 'Message', 'ResponseEnd']);
        driver.disconnect();
      });

      it('should receive messages queued before it', async () => {
        const { driver, calculator } = await createTeardownProvider();
        const delayer = new Delayer();
        const message = createProgress('NEXT');

        calculator.use(delayer);
        driver.deliver(Role.Provider, CONNECTION, addFrame(1, 1n, 1n));
        await flush();
        interruptTeardown(step, calculator, delayer, () => calculator.send(message));
        driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
        await flush();
        driver.take();
        driver.deliver(Role.Provider, NO_CONNECTION, open(8));
        await flush();
        expect(takeFrames(driver)).toMatchObject([
          { kind: FrameKind.Ack },
          { kind: FrameKind.Message, body: encodeBody(message) }
        ]);
        driver.disconnect();
      });

      it('should keep its fragments', async () => {
        const { driver, calculator } = await createTeardownProvider();
        const [delayer, logger] = [new Delayer(), new Logger()];
        const bytes = encodeFrame(logFrame('fragmented'));
        const deliverPiece = (start: number, end: number, ends: boolean): void =>
          driver.deliver(Role.Provider, CONNECTION, {
            kind: FrameKind.Fragment,
            ends,
            bytes: encodeHex(bytes.subarray(start, end))
          });

        calculator.use(delayer, logger);
        driver.deliver(Role.Provider, CONNECTION, addFrame(1, 1n, 1n));
        await flush();
        interruptTeardown(step, calculator, delayer, () => {
          driver.deliver(Role.Provider, NO_CONNECTION, open(8));
          deliverPiece(0, 8, false);
        });
        driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
        deliverPiece(8, bytes.length, true);
        await flush();
        expect(logger.loggedTexts).toEqual(['fragmented']);
        driver.disconnect();
      });

      it('should keep its deadlines', async () => {
        const { driver, calculator } = await createTeardownProvider();
        const delayer = new Delayer();

        calculator.use(delayer, new Counter());
        driver.deliver(Role.Provider, CONNECTION, addFrame(1, 1n, 1n));
        await flush();
        interruptTeardown(step, calculator, delayer, () => {
          driver.deliver(Role.Provider, NO_CONNECTION, open(8));
          driver.deliver(Role.Provider, CONNECTION, sumFrame(1));
        });
        driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
        await flush();
        driver.take();
        await vi.advanceTimersByTimeAsync(Sum.timeout);
        expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Failure, id: 1, code: ErrorCode.Timeout }]);
        driver.disconnect();
      });
    }
  );

  it('should not cancel a request in the next session', async () => {
    const { driver, calculator } = await createTeardownProvider();
    const controller = new AbortController();
    const confirmation = calculator.send(new Confirm({ question: 'old?' }), { signal: controller.signal });
    const outcome = expect(confirmation).rejects.toEqual(oldEnd());

    await flush();
    driver.take();
    calculator.bindReleaseHook(() => {
      driver.deliver(Role.Provider, NO_CONNECTION, open(8));
      controller.abort();
    });
    driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
    await flush();
    await outcome;
    expect(takeFrames(driver)).toMatchObject([{ kind: FrameKind.Ack }]);
    driver.disconnect();
  });

  it('should keep the deferred credit of the next session', async () => {
    const { driver, calculator } = await createConnectedProvider();
    const delayer = new Delayer();

    calculator.use(delayer, new Counter());
    driver.deliver(Role.Provider, CONNECTION, addFrame(1, 1n, 1n));
    await flush();
    driver.take();
    delayer.delayedRequests[0]!.signal.addEventListener('abort', () => {
      driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
      driver.deliver(Role.Provider, NO_CONNECTION, open(8));
      driver.queuedBytes = 16 * 1024 * 1024;
      driver.deliver(Role.Provider, CONNECTION, sumFrame(1));
    });
    // The cancelled request finishes only after its listener began the next session.
    driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Cancel, id: 1 });
    driver.queuedBytes = 0;
    driver.resumeWrites();
    await flush();
    expect(takeFrames(driver)).toContainEqual(expect.objectContaining({ kind: FrameKind.MessageCredit, id: 1 }));
    driver.disconnect();
  });

  it('should finish the teardown if a strategy fails', async () => {
    const { driver, calculator } = await createTeardownProvider();
    const delayer = new Delayer();
    const events = recordEvents(calculator);
    const failure = new Error('release failed');
    const { emit } = captureReportedErrors(failure);

    calculator.use(delayer);
    driver.deliver(Role.Provider, CONNECTION, addFrame(1, 1n, 1n));
    await flush();
    calculator.bindReleaseHook(() => {
      throw failure;
    });
    calculator.close();
    await flush();
    expect(emit).toHaveBeenCalledWith('uncaughtException', failure, 'uncaughtException');
    expect(delayer.delayedRequests[0]!.signal.aborted).toBe(true);
    expect(events).toEqual(['close:ClosedChannel']);
    await expect(calculator.closeEvent).resolves.toBe(ErrorCode.ClosedChannel);
    expect(driver.isOpen).toBe(false);
  });

  describe('a channel that ends during teardown', () => {
    it.each([
      { mode: 'close', reason: ErrorCode.ClosedChannel },
      { mode: 'disconnect', reason: ErrorCode.ConnectionLoss }
    ])('should publish both ends and keep the reason of the session ($mode)', async ({ mode, reason }) => {
      const { driver, calculator } = await createTeardownProvider();
      const outcome = expect(calculator.send(new Confirm({ question: 'old?' }))).rejects.toEqual(oldEnd());
      const events = recordEvents(calculator);

      await flush();
      calculator.bindReleaseHook(() => {
        if (mode === 'close') calculator.close();
        else driver.disconnect();
      });
      driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
      await flush();
      await outcome;
      expect(events).toEqual(['close:Denial', `close:${ErrorCode[reason]}`]);
      await expect(calculator.closeEvent).resolves.toBe(reason);
      expect(driver.isOpen).toBe(false);
    });

    it('should not accept an open while it publishes the old end', async () => {
      const { driver, calculator } = await createTeardownProvider();
      const events = recordEvents(calculator);
      let isFirst = true;

      driver.take();
      calculator.subscribeClose(() => {
        if (!isFirst) return;
        isFirst = false;
        driver.deliver(Role.Provider, NO_CONNECTION, open(8));
      });
      calculator.bindReleaseHook(() => calculator.close());
      driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
      await flush();
      // An Ack without a later Close would leave the peer with a session that no longer exists.
      expect(takeFrames(driver)).toEqual([]);
      expect(events).toEqual(['close:Denial', 'close:ClosedChannel']);
    });
  });

  it('should publish the end of each session', async () => {
    const { driver, transport, calculator } = await createTeardownProvider();
    const events = recordEvents(calculator);
    const submit = driver.submit.bind(driver);

    calculator.bindReleaseHook(() => {
      FullBatch.prepare(transport, Role.Provider);
      vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
        const outcome = submit(batch, sequence);

        driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Close, reason: ErrorCode.Overload });

        return outcome;
      });
      driver.deliver(Role.Provider, NO_CONNECTION, open(8));
    });
    driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
    await flush();
    expect(events).toEqual(['close:Denial', 'close:Overload', 'handshake']);
    expect(calculator.connection).toBeUndefined();
    driver.disconnect();
  });

  describe('a provider whose session times out', () => {
    const TIMEOUT_MS = 400;

    it.each([{ step: 'release' }, { step: 'submission' }])(
      'should accept an open during its close ($step)',
      async ({ step }) => {
        const { driver, transport, calculator } = await createTeardownProvider(HEALTH_CHECK);
        const events = recordEvents(calculator);
        const delayer = new Delayer();
        const healthReports: number[] = [];
        const submit = driver.submit.bind(driver);
        const reconnect = (): void => {
          driver.deliver(Role.Provider, NO_CONNECTION, open(8));
          driver.deliver(Role.Provider, CONNECTION, addFrame(1, 2n, 2n));
        };

        calculator.use(delayer);
        calculator.subscribeHealth((health) => healthReports.push(health));
        await vi.advanceTimersByTimeAsync(TIMEOUT_MS - 50);
        expect(healthReports).toHaveLength(1);
        if (step === 'release') calculator.bindReleaseHook(reconnect);
        driver.take();
        FullBatch.prepare(transport, Role.Provider);
        if (step === 'submission')
          vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
            const outcome = submit(batch, sequence);

            reconnect();

            return outcome;
          });
        // Microtasks would flush the batch before the timeout adds its Close.
        vi.advanceTimersByTime(50);
        await flush();
        expect(events).toEqual(['close:Timeout', 'ack']);
        expect(calculator.connection).toBe(CONNECTION);
        expect(delayer.delayedRequests).toHaveLength(1);
        expect(delayer.delayedRequests[0]!.signal.aborted).toBe(false);
        delayer.delayedRequests[0]!.respond(4n);
        await flush();
        expect(takeFrames(driver).map(({ kind }) => FrameKind[kind])).toEqual(['Close', 'Ack', 'ResponseEnd']);
        // The next session was never unhealthy, so it doesn't recover either.
        expect(healthReports).toHaveLength(1);
        driver.disconnect();
      }
    );
  });

  it('should report a recovery during a health report', async () => {
    const { driver, calculator } = await createConnectedProvider(HEALTH_CHECK);
    const reports: [string, number][] = [];

    calculator.subscribeHealth((health) => {
      reports.push(['first', health]);
      if (reports.length > 1) return;
      driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Pong });
    });
    calculator.subscribeHealth((health) => reports.push(['second', health]));
    await vi.advanceTimersByTimeAsync(450);

    const [unhealthy, healthy] = [reports[0]![1], reports.at(-1)![1]];

    expect(healthy).not.toBe(unhealthy);
    expect(reports).toEqual([
      ['first', unhealthy],
      ['second', unhealthy],
      ['first', healthy],
      ['second', healthy]
    ]);
    driver.disconnect();
  });

  it.each(['close', 'replace'])('should discard a recovery when the session ends (%s)', async (mode) => {
    const { driver, calculator } = await createConnectedProvider(HEALTH_CHECK);
    const events = recordEvents(calculator);

    calculator.subscribeHealth(() => {
      events.push('health');
      if (events.length > 1) return;
      driver.deliver(Role.Provider, CONNECTION, { kind: FrameKind.Pong });
      if (mode === 'close') calculator.close();
      else {
        driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
        driver.deliver(Role.Provider, NO_CONNECTION, open(8));
      }
    });
    await vi.advanceTimersByTimeAsync(450);
    expect(events).toEqual(
      mode === 'close' ? ['health', 'close:ClosedChannel'] : ['health', 'close:Denial', 'handshake', 'ack']
    );
    driver.disconnect();
  });

  it('should drop a frame whose health report ends its session', async () => {
    const { driver, calculator } = await createConnectedProvider(HEALTH_CHECK);
    const delayer = new Delayer();
    let reportCount = 0;

    calculator.use(delayer);
    calculator.subscribeHealth(() => {
      if (++reportCount !== 2) return;
      driver.deliver(Role.Provider, CONNECTION, PEER_CLOSE);
      driver.deliver(Role.Provider, NO_CONNECTION, open(8));
    });
    await vi.advanceTimersByTimeAsync(350);
    expect(reportCount).toBe(1);
    driver.deliver(Role.Provider, CONNECTION, addFrame(1, 1n, 1n));
    await flush();
    expect(reportCount).toBe(2);
    expect(delayer.delayedRequests).toHaveLength(0);

    // The dropped request must not occupy its ID in the next session.
    driver.deliver(Role.Provider, CONNECTION, addFrame(1, 2n, 2n));
    await flush();
    expect(delayer.delayedRequests).toHaveLength(1);
    driver.disconnect();
  });
});
