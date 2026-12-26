import { ErrorCode } from '@typeport/duplex-core';
import { expect, it } from 'vitest';

import { BATCH_RECEIVED, PORT_DISCONNECTED, PortRecordCodec } from '../src/index.js';

it('should_distinguish_receipts_disconnects_and_unknown_messages', () => {
  expect(BATCH_RECEIVED).toBe('duplex:received');
  expect(PORT_DISCONNECTED).toBe('duplex:disconnected');
  expect(PortRecordCodec.encodeDisconnect(ErrorCode.Panic)).toEqual([PORT_DISCONNECTED, ErrorCode.Panic]);
  expect(PortRecordCodec.decodeDisconnect([PORT_DISCONNECTED, ErrorCode.Panic])).toBe(ErrorCode.Panic);
  for (const reason of [undefined, 'Panic', NaN, 1.5, 0xffff])
    expect(PortRecordCodec.decodeDisconnect([PORT_DISCONNECTED, reason])).toBe(ErrorCode.ConnectionLoss);
  expect(PortRecordCodec.decodeDisconnect(BATCH_RECEIVED)).toBeUndefined();
  expect(PortRecordCodec.decodeDisconnect(['other', ErrorCode.Panic])).toBeUndefined();
});

it('should_preserve_the_received_view_boundaries', () => {
  const bytes = Uint8Array.of(1, 2, 3);
  const view = bytes.subarray(1, 2);

  expect(PortRecordCodec.decodeBatch(view)).toBe(view);
  expect(PortRecordCodec.decodeBatch(bytes.buffer)).toEqual(bytes);
  expect(PortRecordCodec.decodeBatch([PORT_DISCONNECTED, ErrorCode.Panic])).toBeUndefined();
  expect(PortRecordCodec.decodeBatch(BATCH_RECEIVED)).toBeUndefined();
});
