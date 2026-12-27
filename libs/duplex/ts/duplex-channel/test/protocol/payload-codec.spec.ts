import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '@typeport/duplex-transport';
import { ErrorCode } from '@typeport/duplex-core';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import {
  Adder,
  createConnectedClient,
  Logger,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '@typeport/duplex-test-support/harness/channel';
import { MARKER_OPTIONS, MARKER, createMarkerPair } from '../support/marker-codec.js';

describe('PayloadCodec', () => {
  beforeEach(zeroRandomValues);
  afterEach(restoreMocksAndTimers);

  it('should respond over channels with nonbinary codecs', async () => {
    const { user, calculator, ports } = createMarkerPair();

    calculator.use(new Adder());

    await expect(user.send(new client.Add({ a: 20n, b: 22n }))).resolves.toBe(42n);
    user.close();
    calculator.close();
    ports.port1.close();
  });

  it('should deliver notifications with nonbinary codecs', async () => {
    const { user, calculator, ports } = createMarkerPair();
    const logger = new Logger();

    calculator.use(logger);

    const loggedMessage = logger.waitForNext();

    user.send(new client.Log({ text: 'marked' }));
    await loggedMessage;
    expect(logger.loggedTexts).toEqual(['marked']);
    user.close();
    calculator.close();
    ports.port1.close();
  });

  it('should encode payloads with the channel codec', async () => {
    const { driver, user } = await createConnectedClient(MARKER_OPTIONS);

    void user.send(new client.Log({ text: 'a' }));
    await settle();

    const bodies = driver
      .take()
      .flatMap((batch) => batch.frames)
      .flatMap((frame) => (frame.kind === FrameKind.Message ? [frame.body] : []));

    expect(bodies).toEqual([MARKER.toString(16) + '0161']);
  });

  it('should reject messages encoded with a different codec', async () => {
    const { user, calculator, ports } = createMarkerPair(NO_CHECKS);

    calculator.use(new Adder());

    await expect(user.send(new client.Add({ a: 20n, b: 22n }))).rejects.toEqual(
      ChannelError.reject(ErrorCode.MalformedMessage)
    );
    user.close();
    calculator.close();
    ports.port1.close();
  });
});
