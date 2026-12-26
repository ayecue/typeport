import { Capabilities, Role } from '@typeport/duplex-core';

import { shareInRealm } from './realm.js';

/** The permission of one role driver to attach its channels to a port. */
export class WorkerAttachment {
  static readonly #roles = shareInRealm('attachments', () => ({
    client: new WorkerAttachment(Role.Client),
    provider: new WorkerAttachment(Role.Provider)
  }));

  private constructor(readonly role: Role) {
    Object.freeze(this);
  }

  static create(role: Role): WorkerAttachment {
    if (role === Role.Client) return WorkerAttachment.#roles.client;
    if (role === Role.Provider) return WorkerAttachment.#roles.provider;
    throw new TypeError(`role must be Role.Client or Role.Provider, got ${role}`);
  }

  static combine(attachments: readonly WorkerAttachment[]): Capabilities {
    let capabilities: Capabilities = Capabilities.PERSISTENT;

    for (const attachment of attachments) {
      const permission = WorkerAttachment.#resolvePermission(attachment);

      if ((capabilities & permission) !== 0) throw new TypeError('a role can only be attached once to a port');
      capabilities |= permission;
    }

    if (capabilities === Capabilities.PERSISTENT) throw new TypeError('a port requires the attachment of a role');

    return capabilities;
  }

  static #resolvePermission(attachment: WorkerAttachment): Capabilities {
    if (attachment === WorkerAttachment.#roles.client) return Capabilities.CLIENT;
    if (attachment === WorkerAttachment.#roles.provider) return Capabilities.PROVIDER;
    throw new TypeError('expected the attachment of a worker driver');
  }
}
