import { ErrorCode } from '@typeport/duplex-core';
import { describe, expect, it } from 'vitest';

import { BATCH_RECEIVE_TAG, PORT_DISCONNECT_TAG, PortRecordCodec } from '../src/index.js';

describe('local message protocol', () => {
  it('should distinguish receipts disconnects and unknown messages', () => {
    expect(BATCH_RECEIVE_TAG).toBe('duplex:received');
    expect(PORT_DISCONNECT_TAG).toBe('duplex:disconnected');
    expect(PortRecordCodec.encodeDisconnect(ErrorCode.Panic)).toEqual([PORT_DISCONNECT_TAG, ErrorCode.Panic]);
    expect(PortRecordCodec.decodeDisconnect([PORT_DISCONNECT_TAG, ErrorCode.Panic])).toBe(ErrorCode.Panic);
    for (const reason of [undefined, 'Panic', NaN, 1.5, 0xffff])
      expect(PortRecordCodec.decodeDisconnect([PORT_DISCONNECT_TAG, reason])).toBe(ErrorCode.ConnectionLoss);
    expect(PortRecordCodec.decodeDisconnect(BATCH_RECEIVE_TAG)).toBeUndefined();
    expect(PortRecordCodec.decodeDisconnect(['other', ErrorCode.Panic])).toBeUndefined();
  });

  it('should preserve the received view boundaries', () => {
    const bytes = Uint8Array.of(1, 2, 3);
    const view = bytes.subarray(1, 2);

    expect(PortRecordCodec.decodeBatch(view)).toBe(view);
    expect(PortRecordCodec.decodeBatch(bytes.buffer)).toEqual(bytes);
    expect(PortRecordCodec.decodeBatch([PORT_DISCONNECT_TAG, ErrorCode.Panic])).toBeUndefined();
    expect(PortRecordCodec.decodeBatch(BATCH_RECEIVE_TAG)).toBeUndefined();
  });

  it('should round trip every defined error code without aliasing encoded tuples', () => {
    const codes = [
      ErrorCode.ClosedChannel,
      ErrorCode.Timeout,
      ErrorCode.VersionMismatch,
      ErrorCode.Busy,
      ErrorCode.ConnectionLoss,
      ErrorCode.Panic,
      ErrorCode.UnhandledMessage,
      ErrorCode.DroppedMessage,
      ErrorCode.HandlerFailure,
      ErrorCode.MalformedMessage,
      ErrorCode.UnsupportedVersion,
      ErrorCode.Denial,
      ErrorCode.Cancellation,
      ErrorCode.Insecure,
      ErrorCode.Overload,
      ErrorCode.Invalid
    ];

    for (const code of codes) {
      const tuple = PortRecordCodec.encodeDisconnect(code);

      expect(tuple).toEqual([PORT_DISCONNECT_TAG, code]);
      expect(PortRecordCodec.decodeDisconnect(tuple)).toBe(code);
    }

    expect(PortRecordCodec.encodeDisconnect(ErrorCode.Busy)).not.toBe(PortRecordCodec.encodeDisconnect(ErrorCode.Busy));
  });

  it('should map zero out of range and non number disconnect codes to the fallback code', () => {
    for (const code of [0, -1, 17, 999, Infinity, -Infinity, null, true, {}, '16', new Number(16)]) {
      expect(PortRecordCodec.decodeDisconnect([PORT_DISCONNECT_TAG, code])).toBe(ErrorCode.ConnectionLoss);
    }
  });

  it('should ignore non array and non matching disconnect records', () => {
    for (const data of [
      null,
      undefined,
      0,
      PORT_DISCONNECT_TAG,
      { 0: PORT_DISCONNECT_TAG, 1: ErrorCode.Busy, length: 2 },
      new Set([PORT_DISCONNECT_TAG, ErrorCode.Busy]),
      Uint8Array.of(1, 2),
      [new String(PORT_DISCONNECT_TAG), ErrorCode.Busy]
    ]) {
      expect(PortRecordCodec.decodeDisconnect(data)).toBeUndefined();
    }

    expect(PortRecordCodec.decodeDisconnect([PORT_DISCONNECT_TAG, ErrorCode.Busy, 'extra'])).toBe(ErrorCode.Busy);
  });

  it('should wrap array buffers without copying and reject non buffer views', () => {
    const buffer = new ArrayBuffer(4);
    const source = new Uint8Array(buffer);

    source.set([10, 20, 30, 40]);

    const view = PortRecordCodec.decodeBatch(buffer)!;

    expect(view).toBeInstanceOf(Uint8Array);
    expect(view.buffer).toBe(buffer);
    expect(view.byteOffset).toBe(0);
    expect(view.byteLength).toBe(4);
    expect(Array.from(view)).toEqual([10, 20, 30, 40]);

    view[0] = 99;
    expect(source[0]).toBe(99);

    const emptyBuffer = new ArrayBuffer(0);

    expect(PortRecordCodec.decodeBatch(emptyBuffer)!.buffer).toBe(emptyBuffer);
    expect(PortRecordCodec.decodeBatch(new Uint8Array(0))).toHaveLength(0);
    expect(PortRecordCodec.decodeBatch(new DataView(buffer))).toBeUndefined();
    expect(PortRecordCodec.decodeBatch(new SharedArrayBuffer(4))).toBeUndefined();
  });
});
