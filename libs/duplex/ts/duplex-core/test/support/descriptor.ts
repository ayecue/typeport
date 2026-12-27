import { BODY } from '@typeport/typedef-core';

import { Message, Role, type HandshakePayloadDescriptor, type Protocol } from '../../src/index.js';

export class ClientCommand extends Message<Role.Client, { text: string }> {
  static readonly id = 0;
  static readonly since = 0;
  static readonly sender = Role.Client;

  get text(): string {
    return this[BODY].text;
  }
}

export class ProviderNotice extends Message<Role.Provider, { code: number }> {
  static readonly id = 1;
  static readonly since = 0;
  static readonly sender = Role.Provider;

  get code(): number {
    return this[BODY].code;
  }
}

export class DemoHandshake {
  static readonly hasOpen = true;
  declare static readonly payloads?: HandshakePayloadDescriptor<string, number, boolean>;
}

export const DemoProtocol = {
  channel: 'demo',
  channelId: 123,
  version: { major: 1, minor: 2 },
  core: { major: 1, minor: 0 },
  versions: [{ fingerprint: 10 }, { fingerprint: 20 }],
  peers: [Role.Client, Role.Provider] as const,
  messages: [[ProviderNotice], [ClientCommand]],
  handshake: DemoHandshake
} satisfies Protocol;
