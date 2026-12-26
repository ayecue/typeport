import { ErrorCode } from '@typeport/duplex-core';

export function isErrorCode(value: unknown): value is ErrorCode {
  return typeof value === 'number' && Number.isInteger(value) && Object.hasOwn(ErrorCode, value);
}
