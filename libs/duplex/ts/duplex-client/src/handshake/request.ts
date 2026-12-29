import { CORE, HandshakeValue } from '@typeport/duplex-core';
import {
  FrameKind,
  type HandshakePayload,
  type OpenControl,
  type VersionTable
} from '@typeport/duplex-channel/endpoint';

const OPEN_ID_BYTES = 4;

/** The Open of a connection. Every repetition has the same ID and payload, which is encoded once. */
export class HandshakeRequest {
  readonly control: OpenControl;

  constructor(flavour: VersionTable, payload: HandshakePayload, random: Uint8Array, open: unknown) {
    const { version } = flavour;

    this.control = {
      kind: FrameKind.Open,
      id: HandshakeRequest.#createId(random),
      core: CORE,
      protocol: version,
      fingerprint: flavour.getFingerprint(version.minor) ?? 0,
      payload: payload.encode(HandshakeValue.Open, open)
    };
  }

  get id(): number {
    return this.control.id;
  }

  static #createId(random: Uint8Array): number {
    return new DataView(random.buffer, random.byteOffset, random.byteLength).getUint32(
      random.byteLength - OPEN_ID_BYTES,
      true
    );
  }
}
