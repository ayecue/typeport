import type { IMessage, VersionNumber } from '@typeport/duplex-core';
import { PendingEncoding, type SendSession } from '@typeport/duplex-strategy';

export class PendingProvider {
  readonly #version: VersionNumber;

  constructor(version: VersionNumber) {
    this.#version = { ...version };
  }

  select(type: IMessage, session: SendSession): PendingEncoding {
    // The accepted codec resolves the remote type and its introduction minor after conversion.
    if (!session.native)
      return session.major < this.#version.major ? PendingEncoding.Encode : PendingEncoding.Unavailable;
    if (session.major !== this.#version.major || type.since > session.minor) return PendingEncoding.Unavailable;

    return session.minor >= this.#version.minor ? PendingEncoding.Copy : PendingEncoding.Encode;
  }
}
