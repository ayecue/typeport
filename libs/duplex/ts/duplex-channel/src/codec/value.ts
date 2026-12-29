import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import type { HandshakeValue, IHandshake } from '@typeport/duplex-core';
import type { PayloadCodec } from './payload.js';

export const NO_BYTES = new Uint8Array(0);

export class HandshakePayload {
  readonly #handshake: IHandshake | undefined;
  readonly #codec: PayloadCodec;

  constructor(handshake: IHandshake | undefined, codec: PayloadCodec) {
    this.#handshake = handshake;
    this.#codec = codec;
  }

  decode(kind: HandshakeValue, payload: Uint8Array): unknown {
    if (this.#handshake === undefined) return undefined;

    const reader = new BinaryReader(payload);
    const value = this.#codec.decodeHandshake(this.#handshake, kind, reader);

    reader.verifyEnd();

    return value;
  }

  encode(kind: HandshakeValue, value: unknown): Uint8Array {
    if (this.#handshake === undefined) return NO_BYTES;

    const writer = new BinaryWriter();

    this.#codec.encodeHandshake(this.#handshake, kind, value, writer);

    return writer.getBytes();
  }
}
