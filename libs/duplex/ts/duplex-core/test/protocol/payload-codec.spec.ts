import { afterEach, beforeEach, describe, expect, it } from 'vitest';

import { FrameKind } from '../../src/definition.generated.js';
import { ChannelError, ErrorCode } from '../../src/index.js';
import * as client from '../calculator.client.generated.js';
import {
  Adder,
  createConnectedClient,
  Logger,
  NO_CHECKS,
  restoreMocksAndTimers,
  settle,
  zeroRandomValues
} from '../support/channel.js';
import { MARKER_OPTIONS, MARKER, createMarkerPair } from '../support/marker-codec.js';

describe('PayloadCodec', () => {
  beforeEach(zeroRandomValues);
  afterEach(restoreMocksAndTimers);

  it('should respond over channels of a codec other than binary', async () => {
    const { user, calculator, ports } = createMarkerPair();

    calculator.use(new Adder());

    await expect(user.send(new client.Add({ a: 20n, b: 22n }))).resolves.toBe(42n);
    user.close();
    calculator.close();
    ports.port1.close();
  });

  it('should deliver notifications of a codec other than binary', async () => {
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

  it('should write payloads with the codec of their channel', async () => {
    const { driver, user } = await createConnectedClient(MARKER_OPTIONS);

    void user.send(new client.Log({ text: 'a' }));
    await settle();

    const bodies = driver
      .take()
      .flatMap((batch) => batch.frames)
      .flatMap((frame) => (frame.kind === FrameKind.Message ? [frame.body] : []));

    expect(bodies).toEqual([MARKER.toString(16) + '0161']);
  });

  it('should reject a message a channel of another codec wrote', async () => {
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
