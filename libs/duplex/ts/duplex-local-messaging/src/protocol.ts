import { ErrorCode } from '@typeport/duplex-core';

// Shared with Rust's PostMessageDriver. These controls are local to the port.
export const BATCH_RECEIVE_TAG = 'duplex:received';
export const PORT_DISCONNECT_TAG = 'duplex:disconnected';

export const PortRecordCodec = {
  encodeDisconnect(reason: ErrorCode): [typeof PORT_DISCONNECT_TAG, ErrorCode] {
    return [PORT_DISCONNECT_TAG, reason];
  },

  /** Returns `undefined` for other records, and `ConnectionLoss` for a disconnect with an invalid reason. */
  decodeDisconnect(data: unknown): ErrorCode | undefined {
    if (!Array.isArray(data) || data[0] !== PORT_DISCONNECT_TAG) return undefined;

    const code: unknown = data[1];

    return typeof code === 'number' && Number.isInteger(code) && Object.hasOwn(ErrorCode, code)
      ? code
      : ErrorCode.ConnectionLoss;
  },

  /** Returns the batch without copying it, or `undefined` for other records. */
  decodeBatch(data: unknown): Uint8Array | undefined {
    if (data instanceof Uint8Array) return data;
    if (data instanceof ArrayBuffer) return new Uint8Array(data);

    return undefined;
  }
} as const;
