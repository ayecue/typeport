import type { IMessage, VersionNumber } from '@typeport/duplex-core';
import { PendingEncoding, type SendSession } from '@typeport/duplex-strategy';

export class PendingClient {
  readonly #version: VersionNumber;

  constructor(version: VersionNumber) {
    this.#version = { ...version };
  }

  select(type: IMessage, session: SendSession): PendingEncoding {
    if (!session.native || session.major !== this.#version.major || type.since > session.minor)
      return PendingEncoding.Unavailable;

    return session.minor >= this.#version.minor ? PendingEncoding.Copy : PendingEncoding.Encode;
  }
}
