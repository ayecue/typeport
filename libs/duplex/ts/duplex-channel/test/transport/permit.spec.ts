import { describe, expect, it } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { NO_LIMIT, type Control } from '@typeport/duplex-transport/endpoint';
import { Bundle, ChannelErrorKind } from '@typeport/duplex-transport';
import { CORE, ErrorCode, Role } from '@typeport/duplex-core';
import { Calculation } from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  ack,
  CHANNEL,
  CONNECTION,
  createBatch,
  NO_CONNECTION,
  open
} from '@typeport/duplex-test-support/harness/channel';
import { createEndpointTransport } from '../support/endpoint.js';
import { encodeFrame } from '@typeport/duplex-test-support/harness/frames';
import { TurnScheduler } from '@typeport/duplex-test-support/harness/scheduler';
import { ping, pong } from '../support/transport/batches.js';

describe('endpoint write permits', () => {
  it('should consume the permit before the commit callback and preserve the next write', () => {
    const { attach, driver } = createEndpointTransport();
    const client = attach(Role.Client).writer;
    const provider = attach(Role.Provider).writer;
    const first = client.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);
    const events: string[] = [];

    first.encoder.writeControl(ping);
    first.commit(false, {
      handleCommit() {
        events.push('commit');

        const second = provider.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);

        second.encoder.writeControl(pong);
        first.discard();
        expect(() => first.commitWith(() => events.push('duplicate'))).toThrow(
          expect.objectContaining({ kind: ChannelErrorKind.Unavailable })
        );
        expect(second.commitWith(() => events.push('transition'))).toBe(true);
        expect(() => second.commit()).toThrow(expect.objectContaining({ kind: ChannelErrorKind.Unavailable }));
      }
    });

    client.flushAll();
    expect(events).toEqual(['commit', 'transition']);
    expect(driver.take()).toEqual([
      createBatch(Role.Client, CONNECTION, ping),
      createBatch(Role.Provider, CONNECTION, pong)
    ]);
  });

  it('should keep the original route during nested admission and discard only once', () => {
    const { attach, driver } = createEndpointTransport();
    const first = attach(Role.Client).writer;
    const other = attach(Role.Client, CHANNEL + 1).writer;
    const pending = first.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);

    pending.encoder.writeControl(ping);
    expect(first.tryBegin(2, Bundle.COMMON, 0, NO_LIMIT)).toBeUndefined();
    expect(() => other.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT)).toThrow(
      expect.objectContaining({ kind: ChannelErrorKind.Rejection, code: ErrorCode.Overload })
    );
    pending.commit();

    const discarded = first.begin(2, Bundle.COMMON, 0, NO_LIMIT);

    discarded.encoder.writeControl(pong);
    discarded.discard();

    const next = other.begin(3, Bundle.COMMON, 0, NO_LIMIT);

    next.encoder.writeControl(pong);
    discarded.discard();
    expect(() => discarded.commit()).toThrow(expect.objectContaining({ kind: ChannelErrorKind.Unavailable }));
    next.commit();
    other.flushAll();
    expect(driver.take()).toEqual([
      createBatch(Role.Client, CONNECTION, ping),
      { ...createBatch(Role.Client, 3, pong), channel: CHANNEL + 1 }
    ]);
  });

  it.each([
    ['Open', Role.Provider, open()],
    ['Ack', Role.Client, ack()],
    ['Listen', Role.Client, { kind: FrameKind.Listen }],
    [
      'Refuse',
      Role.Client,
      {
        kind: FrameKind.Refuse,
        id: 1,
        reason: ErrorCode.Busy,
        core: CORE,
        protocol: Calculation.version,
        majors: [1],
        payload: new Uint8Array()
      }
    ]
  ] satisfies [string, Role, Control][])(
    'should reject %s from the wrong role before transition',
    (_, role, control) => {
      const { attach, driver } = createEndpointTransport();
      const writer = attach(role).writer;
      const permit = writer.tryBegin(undefined, Bundle.COMMON, 0, NO_LIMIT)!;
      let transitioned = false;

      permit.encoder.writeControl(control);
      expect(() =>
        permit.commitWith(() => {
          transitioned = true;
        })
      ).toThrow(TypeError);
      expect(transitioned).toBe(false);

      const valid = writer.tryBegin(undefined, Bundle.COMMON, 0, NO_LIMIT)!;
      const frame = role === Role.Client ? open() : ack();

      valid.encoder.writeControl(frame);
      valid.commit();
      writer.flushAll();
      expect(driver.take()).toEqual([createBatch(role, NO_CONNECTION, frame)]);
    }
  );

  it('should reject a client listen with the batch final frame flag', () => {
    const { attach } = createEndpointTransport();
    const writer = attach(Role.Client).writer;
    const permit = writer.tryBegin(undefined, Bundle.COMMON, 0, NO_LIMIT)!;

    const lastFrameFlag = 0x80;

    permit.encoder.writeRawFrame(FrameKind.Listen | lastFrameFlag, new Uint8Array());
    expect(() => permit.commit()).toThrow(TypeError);
  });

  it('should reject an endpoint fragment containing a control for the opposite role', () => {
    const { attach } = createEndpointTransport();
    const writer = attach(Role.Client).writer;
    const permit = writer.tryBegin(undefined, Bundle.COMMON, 0, NO_LIMIT)!;

    permit.encoder.writeRawFrame(FrameKind.Fragment, Uint8Array.of(1, ...encodeFrame(ack())));
    expect(() => permit.commit()).toThrow(TypeError);
  });

  it('should reject partial or multiple frames without leaking bytes or a writer turn', () => {
    const { attach, driver } = createEndpointTransport();
    const writer = attach(Role.Client).writer;
    const partial = writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);

    partial.encoder.appendFrame(encodeFrame(ping).subarray(0, 1));
    expect(() => partial.commit()).toThrow(TypeError);

    const multiple = writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);

    multiple.encoder.appendFrame(Uint8Array.of(...encodeFrame(ping), ...encodeFrame(pong)));
    expect(() => multiple.commit()).toThrow(TypeError);
    expect(writer.hasCapacity).toBe(true);
    writer.flushAll();
    expect(driver.take()).toEqual([]);
  });

  it.each(['transition', 'listener'])('should run the %s before resuming an interrupted flush', (callback) => {
    class FlushScheduler extends TurnScheduler {
      onSchedule?: () => void;

      override defer(task: () => void): void {
        super.defer(task);
        this.onSchedule?.();
      }
    }

    const scheduler = new FlushScheduler();
    const { attach, driver } = createEndpointTransport(undefined, scheduler);
    const writer = attach(Role.Provider).writer;
    const permit = writer.tryBegin(undefined, Bundle.COMMON, 0, NO_LIMIT)!;

    permit.encoder.writeControl(ack());
    writer.flushAll();
    scheduler.onSchedule = () => writer.flushAll();

    const submissionCounts: number[] = [];
    const recordSubmissions = () => submissionCounts.push(driver.postedBatches.length);

    if (callback === 'transition') expect(permit.commitWith(recordSubmissions)).toBe(true);
    else permit.commit(false, { handleCommit: recordSubmissions });
    expect(submissionCounts).toEqual([0]);
    writer.flushAll();
    expect(driver.take()).toEqual([createBatch(Role.Provider, NO_CONNECTION, ack())]);
  });
});
