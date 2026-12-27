import { describe, expect, it } from 'vitest';

import { BinaryWriter } from '@typeport/typecast-binary';
import { FrameKind } from '@typeport/duplex-core/wire';
import { FrameEncoder, NO_LIMIT, type WritePermit } from '@typeport/duplex-transport/endpoint';
import { Bundle, ChannelError, ChannelErrorKind } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';

import { Log, UserChannel } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { CallbackCodec } from '@typeport/duplex-test-support/harness/callback-codec';
import {
  ack,
  CHANNEL,
  CONNECTION,
  createBatch,
  logFrame,
  NO_CHECKS,
  NO_CONNECTION
} from '@typeport/duplex-test-support/harness/channel';
import { createEndpointTransport } from '../support/endpoint.js';
import { RetainingCodec, writeLog } from '../support/transport/encoding.js';

describe('endpoint encoding', () => {
  it.each([0, 1, 30, 31, 62, 63, 127, 128, 16383, 16384])(
    'should accept exactly one frame with a %i byte body',
    (length) => {
      const { attach } = createEndpointTransport();
      const writer = attach(Role.Provider).writer;
      const source = new BinaryWriter();
      const encoder = new FrameEncoder(source);

      encoder.writeRawFrame(FrameKind.ResponseItem, new Uint8Array(length));

      const bytes = source.getBytes();

      for (const malformed of [bytes.subarray(0, -1), Uint8Array.of(...bytes, 0)]) {
        const invalid = writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);

        invalid.encoder.appendFrame(malformed);
        expect(() => invalid.commit()).toThrow(TypeError);
      }

      const complete = writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);

      complete.encoder.appendFrame(bytes);
      expect(complete.commitWith(() => {})).toBe(true);
    }
  );

  it('should reject a truncated length even when the writer still contains the original header', () => {
    const { attach, driver } = createEndpointTransport();
    const writer = attach(Role.Client).writer;
    const codec = new RetainingCodec();
    const permit = writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);

    writeLog(permit, 'original', codec);
    codec.writer!.truncate(1);
    expect(() => permit.commit()).toThrow(TypeError);
    expect(writer.hasCapacity).toBe(true);
    writer.flushAll();
    expect(driver.take()).toEqual([]);
  });

  it('should preserve a replacement write when a retained buffer revokes the permit during view creation', () => {
    const { attach, driver } = createEndpointTransport();
    const writer = attach(Role.Client).writer;
    const codec = new RetainingCodec();
    const first = writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);
    let replacement: WritePermit;

    writeLog(first, 'x'.repeat(40), codec);

    const source = codec.writer!;
    const size = source.size;
    const capacity = source.getBytes().buffer.byteLength;

    // At full capacity getBytes returns the writer's own array, which the codec can retain.
    source.writeRaw(new Uint8Array(capacity - size));

    const bytes = source.getBytes();
    const subarray = bytes.subarray.bind(bytes);

    source.truncate(size);
    bytes.subarray = (start, end) => {
      first.discard();
      replacement = writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);
      writeLog(replacement, 'current');

      return subarray(start, end);
    };

    expect(() => first.commit()).toThrow(expect.objectContaining({ kind: ChannelErrorKind.Unavailable }));
    replacement!.commit();
    writer.flushAll();
    expect(driver.take()).toEqual([createBatch(Role.Client, CONNECTION, logFrame('current'))]);
  });

  it('should isolate committed and pending bytes from a retained codec writer', () => {
    const { attach, driver } = createEndpointTransport();
    const first = attach(Role.Client).writer;
    const other = attach(Role.Client, CHANNEL + 1).writer;
    const codec = new RetainingCodec();
    const initial = first.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);

    writeLog(initial, 'first', codec);
    initial.commit();

    const next = first.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);

    writeLog(next, 'second');
    codec.writer!.getBytes().fill(0);
    next.commit();

    const pending = other.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);

    writeLog(pending, 'other');
    codec.writer!.reset();
    codec.writer!.writeRaw(new Uint8Array(48).fill(0xff));
    pending.commit();
    first.flushAll();
    expect(driver.take()).toEqual([
      createBatch(Role.Client, CONNECTION, logFrame('first'), logFrame('second')),
      { ...createBatch(Role.Client, CONNECTION, logFrame('other')), channel: CHANNEL + 1 }
    ]);
  });

  it('should revoke an encoding permit before the codec reuses its route', () => {
    const { attach, driver, scheduler } = createEndpointTransport();
    const original = attach(Role.Client);
    const stale = original.writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);
    const codec = new CallbackCodec();
    let replacement: WritePermit;
    const callbacks: string[] = [];

    codec.interrupt = () => {
      original.detach();

      const current = attach(Role.Client);

      replacement = current.writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);
      writeLog(replacement, 'current');
    };

    writeLog(stale, 'retired', codec);
    original.detach();
    stale.discard();
    expect(() => stale.commit(false, { handleCommit: () => callbacks.push('commit') })).toThrow(
      expect.objectContaining({ kind: ChannelErrorKind.Unavailable })
    );
    expect(() => stale.commitWith(() => callbacks.push('transition'))).toThrow(
      expect.objectContaining({ kind: ChannelErrorKind.Unavailable })
    );
    expect(callbacks).toEqual([]);
    replacement!.commit();
    original.writer.flushAll();
    expect(driver.take()).toEqual([]);
    expect(original.writer.hasCapacity).toBe(false);
    expect(() => original.writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT)).toThrow(ChannelError);
    scheduler.drainDeferred();
    expect(driver.take()).toEqual([createBatch(Role.Client, CONNECTION, logFrame('current'))]);
  });

  it('should preserve prior frames and the original error when a codec throws', () => {
    const { driver, scheduler, transport } = createEndpointTransport();
    const codec = new CallbackCodec();
    const user = new UserChannel(transport, { ...NO_CHECKS, codec });
    const failure = ChannelError.fail({ detail: 'encoding failed' });

    scheduler.drainDeferred();

    const request = driver.take()[0]!.frames.find((frame) => frame.kind === FrameKind.Open)!;

    driver.deliver(Role.Client, NO_CONNECTION, ack(request.id));
    user.send(new Log({ text: 'before' }));
    codec.interrupt = () => {
      throw failure;
    };

    expect(() => user.send(new Log({ text: 'discard' }))).toThrow(
      expect.toSatisfy((error: unknown) => error === failure)
    );
    user.send(new Log({ text: 'after' }));
    scheduler.drainDeferred();
    expect(driver.take()).toEqual([createBatch(Role.Client, CONNECTION, logFrame('before'), logFrame('after'))]);
  });

  it('should roll back an oversized frame without publishing a transition or retrying', () => {
    const { attach, driver, scheduler } = createEndpointTransport();
    const writer = attach(Role.Client).writer;
    const oversized = writer.begin(CONNECTION, Bundle.COMMON, 0, 1);
    const events: string[] = [];

    writeLog(oversized, 'oversized');
    expect(() => oversized.commitWith(() => events.push('transition'))).toThrow(
      expect.objectContaining({ kind: ChannelErrorKind.Rejection, code: ErrorCode.Overload })
    );
    expect(events).toEqual([]);

    const next = writer.begin(CONNECTION, Bundle.COMMON, 0, NO_LIMIT);

    writeLog(next, 'accepted');
    next.commit();
    driver.resumeWrites();
    scheduler.drainDeferred();
    expect(driver.take()).toEqual([createBatch(Role.Client, CONNECTION, logFrame('accepted'))]);
  });
});
