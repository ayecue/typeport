import { Capabilities, Role } from '@typeport/duplex-core';

export class StreamAttachment {
  static readonly #client = new StreamAttachment(Role.Client);
  static readonly #provider = new StreamAttachment(Role.Provider);

  readonly #role: Role;

  private constructor(role: Role) {
    this.#role = role;
    Object.freeze(this);
  }

  get role(): Role {
    return this.#role;
  }

  static create(role: Role): StreamAttachment {
    if (role === Role.Client) return this.#client;
    if (role === Role.Provider) return this.#provider;
    throw new TypeError('Invalid stream role');
  }

  static combine(attachments: readonly StreamAttachment[]): Capabilities {
    let flags: Capabilities = Capabilities.PERSISTENT;

    for (const attachment of attachments) {
      if (attachment !== this.#client && attachment !== this.#provider)
        throw new TypeError('Foreign stream attachment');

      const flag = attachment === this.#client ? Capabilities.CLIENT : Capabilities.PROVIDER;

      if (flags & flag) throw new TypeError('Duplicate stream attachment');
      flags |= flag;
    }

    if (flags === Capabilities.PERSISTENT) throw new TypeError('A stream requires a role');

    return flags;
  }
}
