import { LengthEnvelope } from '../../src/index.js';

export const envelope = LengthEnvelope.instance;

export function encodeFrame(payload: Uint8Array): Uint8Array {
  const header = envelope.createHeader(payload.byteLength);
  const frameBytes = new Uint8Array(header.byteLength + payload.byteLength);

  frameBytes.set(header, 0);
  frameBytes.set(payload, header.byteLength);

  return frameBytes;
}
