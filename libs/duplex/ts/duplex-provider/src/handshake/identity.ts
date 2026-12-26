import { NO_CONNECTION } from '@typeport/duplex-channel/endpoint';

const WORD_BYTES = 4;
const U32_BITS = 32;
const FX_MULTIPLIER = 0x93d765dd;
const FX_ROTATE = 15;
const FIRST_CONNECTION = 1;

export class ConnectionIdentity {
  static generateConnectionId(random: Uint8Array): number {
    const view = new DataView(random.buffer, random.byteOffset, random.byteLength);
    let hash = 0;

    for (let offset = 0; offset < random.byteLength; offset += WORD_BYTES)
      hash = Math.imul((hash + view.getUint32(offset, true)) >>> 0, FX_MULTIPLIER) >>> 0;

    const id = ((hash << FX_ROTATE) | (hash >>> (U32_BITS - FX_ROTATE))) >>> 0;

    return id === NO_CONNECTION ? FIRST_CONNECTION : id;
  }
}
