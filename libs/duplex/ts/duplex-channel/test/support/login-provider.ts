import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import type { BinaryWriter } from '@typeport/typecast-binary';
import { vi } from 'vitest';

import { HandshakeDenial } from '@typeport/duplex-provider';
import { NO_CONNECTION, type OpenControl } from '@typeport/duplex-transport/endpoint';
import { BinaryPayloadCodec } from '../../src/index.js';
import { HandshakeValue, Role, type IHandshake } from '@typeport/duplex-core';
import { Transport } from '@typeport/duplex-transport';
import * as member from '@typeport/duplex-test-support/fixtures/login.client';
import {
  Denial,
  ServiceChannel,
  type Credentials,
  type Session
} from '@typeport/duplex-test-support/fixtures/login.provider';
import {
  MemoryDriver,
  NO_CHECKS,
  open,
  settle,
  waitForSettlement
} from '@typeport/duplex-test-support/harness/channel';
import { decodeHex, encode, writeToHex, type TestFrame } from '@typeport/duplex-test-support/harness/frames';
import { Directory, Doorman } from './login.js';

/** Denies the first connections, and accepts the later ones. */
class FlakyDoorman extends Doorman {
  readonly #denialCount: number;
  connectCount = 0;

  constructor(denialCount: number) {
    super();
    this.#denialCount = denialCount;
  }

  override routeHandshake(credentials: Credentials): Session {
    if (this.connectCount++ < this.#denialCount) throw HandshakeDenial.create(Denial.UnknownUser);

    return super.routeHandshake(credentials);
  }
}

/** Fills the driver once a denial is encoded, so that its Refuse awaits capacity. */
class PressureCodec extends BinaryPayloadCodec {
  readonly #provider: LoginProvider;

  constructor(provider: LoginProvider) {
    super();
    this.#provider = provider;
  }

  override encodeHandshake(handshake: IHandshake, kind: HandshakeValue, value: unknown, writer: BinaryWriter): void {
    super.encodeHandshake(handshake, kind, value, writer);
    if (kind !== HandshakeValue.Refusal || !this.#provider.blocksDenials) return;
    this.#provider.block();
  }
}

/** A provider with an asynchronous connect handler, and the Opens it receives. */
export class LoginProvider {
  static readonly #FULL_BYTES = 16 * 1024 * 1024;

  readonly driver = new MemoryDriver();
  readonly transport: Transport;
  readonly doorman: FlakyDoorman;
  readonly service: ServiceChannel;

  blocksDenials = false;

  private constructor(denialCount: number) {
    this.doorman = new FlakyDoorman(denialCount);
    this.transport = startTransport(this.driver);
    this.service = new ServiceChannel(this.transport, {
      ...NO_CHECKS,
      codec: new PressureCodec(this),
      handshakeHandlers: [this.doorman],
      routers: [new Directory()]
    });
  }

  static async create(denialCount = 0): Promise<LoginProvider> {
    const provider = new LoginProvider(denialCount);

    await settle();
    provider.driver.take();

    return provider;
  }

  static createOpen(id: number): OpenControl {
    const { version, versions, handshake } = member.Login;
    const credentials = new member.Credentials({ user: 'ada', token: 't0k' });
    const payload = decodeHex(
      writeToHex((writer) =>
        BinaryPayloadCodec.INSTANCE.encodeHandshake(handshake, HandshakeValue.Open, credentials, writer)
      )
    );

    return {
      ...(open(id) as OpenControl),
      protocol: version,
      fingerprint: versions[version.minor]!.fingerprint,
      payload
    };
  }

  async receiveOpen(openFrame: OpenControl): Promise<void> {
    this.dispatchOpen(openFrame);
    await waitForSettlement();
  }

  dispatchOpen(openFrame: OpenControl): void {
    const { channelId } = member.Login;

    this.driver.dispatch(
      encode({ channel: channelId, from: Role.Client, connection: NO_CONNECTION, frames: [openFrame] })
    );
  }

  takeFrames(): TestFrame[] {
    return this.driver.take().flatMap((batch) => batch.frames);
  }

  block(): void {
    this.driver.queuedBytes = LoginProvider.#FULL_BYTES;
  }

  async resume(): Promise<void> {
    this.driver.queuedBytes = 0;
    this.driver.resumeWrites();
    await waitForSettlement();
  }

  failEntropyOnce(interrupt?: () => void): void {
    vi.spyOn(this.driver, 'createRandomBytes').mockImplementationOnce(() => {
      interrupt?.();
      throw new Error('no entropy');
    });
  }
}
