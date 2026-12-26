import type { IMessage, VersionNumber } from '@typeport/duplex-core';
import type { PendingEncoding, SendSession } from '@typeport/duplex-strategy';

export class ProviderPending {
  readonly #version: VersionNumber;

  constructor(version: VersionNumber) {
    this.#version = { ...version };
  }

  select(type: IMessage, session: SendSession): PendingEncoding {
    // The accepted codec resolves the wire type and its introduction minor after conversion.
    if (!session.native) return session.major < this.#version.major ? 'encode' : 'unavailable';
    if (session.major !== this.#version.major || type.since > session.minor) return 'unavailable';

    return session.minor >= this.#version.minor ? 'copy' : 'encode';
  }
}
