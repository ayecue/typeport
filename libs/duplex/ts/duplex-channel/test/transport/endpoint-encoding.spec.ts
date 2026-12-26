import { describe, expect, it } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { NO_LIMIT, type WritePermit } from '@typeport/duplex-transport/endpoint';
import { Bundle, ChannelError, ChannelErrorKind } from '@typeport/duplex-transport';
import { ErrorCode, Role } from '@typeport/duplex-core';

import { Log, UserChannel } from '../calculator.client.generated.js';
import { CallbackCodec } from '../support/callback-codec.js';
import { ack, CHANNEL, CONNECTION, createBatch, logFrame, NO_CHECKS, NO_CONNECTION } from '../support/channel.js';
import { createEndpointTransport } from '../support/endpoint.js';
import { RetainingCodec, writeLog } from '../support/transport/encoding.js';

describe('endpoint encoding', () => {
  it('should_isolate_committed_and_pending_bytes_from_a_retained_codec_writer', () => {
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

  it('should_revoke_an_encoding_permit_before_the_codec_reuses_its_route', () => {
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

  it('should_preserve_prior_frames_and_the_original_error_when_a_codec_throws', () => {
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

  it('should_roll_back_an_oversized_frame_without_publishing_a_transition_or_retrying', () => {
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
