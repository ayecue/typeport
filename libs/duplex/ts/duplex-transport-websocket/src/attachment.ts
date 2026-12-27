import { Role, Capabilities } from '@typeport/duplex-core';

export class WebSocketAttachment {
  readonly #permission: Capabilities;

  constructor(role: Role) {
    if (role !== Role.Client && role !== Role.Provider) throw new TypeError('Invalid WebSocket role');
    this.#permission = role === Role.Client ? Capabilities.CLIENT : Capabilities.PROVIDER;
    Object.freeze(this);
  }

  static combine(attachments: readonly WebSocketAttachment[]): Capabilities {
    let capabilities = Capabilities.PERSISTENT;

    for (const attachment of attachments) {
      if (!(attachment instanceof WebSocketAttachment) || !(#permission in attachment))
        throw new TypeError('Expected a WebSocket attachment');
      if (capabilities & attachment.#permission) throw new TypeError('Duplicate WebSocket role');
      capabilities |= attachment.#permission;
    }

    if (capabilities === Capabilities.PERSISTENT) throw new TypeError('Missing WebSocket role');

    return capabilities;
  }
}
