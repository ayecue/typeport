import type { ChannelOptions, MessageRouter } from '@typeport/duplex-channel';
import { Role, type PeerOf, type Protocol } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';
import { ChannelSettings, type ValidationPolicy } from '@typeport/duplex-channel/endpoint';
import type { ProviderOptions } from './options.js';
import { HandshakeHandlerChain, type HandshakeHandler } from './handshake/chain.js';
import { ProviderListener } from './listener/state.js';

const VALIDATION: ValidationPolicy = { validatesInput: true, enforcesTypeLimit: false };

export class ProviderSetup<P extends Protocol, L extends PeerOf<P>> {
  readonly role: ProviderListener;
  readonly settings: ChannelSettings;
  readonly routers: readonly MessageRouter<P, L>[];

  constructor(
    driver: Transport['driver'],
    protocol: P,
    options: ProviderOptions<P, L> | undefined,
    config: Record<string, unknown>
  ) {
    this.settings = new ChannelSettings(
      config as ChannelOptions,
      protocol.flavours?.[driver.transport],
      driver.streamWindow,
      VALIDATION
    );
    this.routers = options?.routers === undefined ? [] : [...options.routers];

    const handshakeHandlers = new HandshakeHandlerChain(
      config.handshakeHandlers as readonly HandshakeHandler<unknown, unknown>[] | undefined
    );
    const migrations = options?.migrations === undefined ? [] : [...options.migrations];

    this.role = new ProviderListener(protocol, this.settings.codec, handshakeHandlers, migrations);
  }

  static validate<P extends Protocol, L extends PeerOf<P>>(
    protocol: P,
    peer: L,
    options: ProviderOptions<P, L> | undefined
  ): Record<string, unknown> {
    const config = (options ?? {}) as Record<string, unknown>;

    if (config.open !== undefined) throw new TypeError('provider channels do not accept a client handshake payload');
    if (protocol.handshake === undefined && config.handshakeHandlers !== undefined)
      throw new TypeError(`protocol "${protocol.channel}" does not declare a handshake`);
    if (peer !== Role.Provider)
      throw new TypeError(`provider channels require the provider peer of "${protocol.channel}"`);

    return config;
  }
}
