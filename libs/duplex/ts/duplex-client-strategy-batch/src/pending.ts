import type { IMessage, VersionNumber } from '@typeport/duplex-core';
import type { PendingEncoding, SendSession } from '@typeport/duplex-strategy';

export class ClientPending {
  readonly #version: VersionNumber;

  constructor(version: VersionNumber) {
    this.#version = { ...version };
  }

  select(type: IMessage, session: SendSession): PendingEncoding {
    if (!session.native || session.major !== this.#version.major || type.since > session.minor) return 'unavailable';

    return session.minor >= this.#version.minor ? 'copy' : 'encode';
  }
}
