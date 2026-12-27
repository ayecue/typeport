import type { MessageRouter } from '@typeport/duplex-channel';
import { Role, type PeerOf, type Protocol } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';
import { ChannelSettings, type ValidationPolicy } from '@typeport/duplex-channel/endpoint';
import type { ClientOptions } from './options.js';
import { ClientRole } from './role.js';

const VALIDATION: ValidationPolicy = { validatesInput: false, enforcesTypeLimit: true };

export class ClientSetup<P extends Protocol, L extends PeerOf<P>> {
  readonly role: ClientRole;
  readonly settings: ChannelSettings;
  readonly routers: readonly MessageRouter<P, L>[];

  constructor(driver: Transport['driver'], protocol: P, options: ClientOptions<P, L> | undefined, open: unknown) {
    this.settings = new ChannelSettings(
      options ?? {},
      protocol.flavours?.[driver.transport],
      driver.streamWindow,
      VALIDATION
    );
    this.routers = options?.routers === undefined ? [] : [...options.routers];
    this.role = new ClientRole(
      protocol,
      this.settings.codec,
      driver.createRandomBytes(),
      open,
      this.settings.healthCheck?.closeThreshold
    );
  }

  static validate<P extends Protocol, L extends PeerOf<P>>(
    protocol: P,
    peer: L,
    options: ClientOptions<P, L> | undefined
  ): unknown {
    if (options?.handshakeHandlers !== undefined)
      throw new TypeError('client channels do not accept provider handshake handlers');
    if (options?.migrations !== undefined) throw new TypeError('client channels do not accept protocol migrations');

    const open = options?.open;

    if (protocol.handshake?.hasOpen) {
      if (open === undefined) throw new TypeError(`protocol "${protocol.channel}" requires a handshake payload`);
    } else if (open !== undefined) {
      throw new TypeError(`protocol "${protocol.channel}" does not declare a handshake payload`);
    }

    if (peer !== Role.Client) throw new TypeError(`client channels require the client peer of "${protocol.channel}"`);

    return open;
  }
}
