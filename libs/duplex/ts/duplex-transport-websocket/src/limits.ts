const DEFAULT_BYTES = 16 * 1024 * 1024;
// ws converts maxPayload to a signed 32-bit integer; a nonpositive result disables its limit.
const MAX_PAYLOAD = 0x7fff_ffff;

export interface WebSocketOptions {
  readonly maxPayload?: number;
  readonly maxPendingBytes?: number;
}

export class WebSocketLimits {
  readonly maxPayload: number;
  readonly maxPendingBytes: number;

  constructor({ maxPayload = DEFAULT_BYTES, maxPendingBytes = DEFAULT_BYTES }: WebSocketOptions = {}) {
    if (!Number.isSafeInteger(maxPayload) || maxPayload < 1 || maxPayload > MAX_PAYLOAD)
      throw new RangeError('Invalid WebSocket maxPayload');
    if (!Number.isSafeInteger(maxPendingBytes) || maxPendingBytes < 1)
      throw new RangeError('Invalid WebSocket maxPendingBytes');
    this.maxPayload = maxPayload;
    this.maxPendingBytes = maxPendingBytes;
    Object.freeze(this);
  }
}
