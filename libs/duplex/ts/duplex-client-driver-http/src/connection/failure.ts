import { ErrorCode } from '@typeport/duplex-core';
import { CodecError } from '@typeport/duplex-transport-http';

const PAYLOAD_TOO_LARGE = 413;
const NOT_FOUND = 404;
const SERVICE_UNAVAILABLE = 503;

export class ResponseError extends Error {
  constructor(readonly status: number) {
    super(`the server responded ${status}`);
  }

  get isSessionEnd(): boolean {
    return this.status === NOT_FOUND || this.status === SERVICE_UNAVAILABLE;
  }

  static getReason(error: unknown): ErrorCode {
    if (error instanceof CodecError) return ErrorCode.MalformedMessage;
    if (error instanceof ResponseError && error.status === PAYLOAD_TOO_LARGE) return ErrorCode.Overload;

    return ErrorCode.ConnectionLoss;
  }
}
