import { startTransport } from '@typeport/duplex-test-support/harness/transport';
import type { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { BinaryPayloadCodec, type ChannelOptions, type PayloadCodec } from '../../src/index.js';
import type { HandshakeValue, IHandshake, IMessage, MessageSegment } from '@typeport/duplex-core';
import * as client from '@typeport/duplex-test-support/fixtures/calculator.client';
import * as provider from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { NO_CHECKS, UntrackedPortDriver } from '@typeport/duplex-test-support/harness/channel';

export const MARKER = 0xa5;

export class MarkerPayloadCodec implements PayloadCodec {
  readonly #binary = BinaryPayloadCodec.INSTANCE;

  encodeMessage(message: Parameters<PayloadCodec['encodeMessage']>[0], frames: BinaryWriter): void {
    frames.writeByte(MARKER);
    this.#binary.encodeMessage(message, frames);
  }

  decodeMessage(type: IMessage, body: BinaryReader): ReturnType<PayloadCodec['decodeMessage']> {
    MarkerPayloadCodec.#readMarker(body);

    return this.#binary.decodeMessage(type, body);
  }

  encodeSegment(type: IMessage, segment: MessageSegment, value: unknown, frames: BinaryWriter): void {
    frames.writeByte(MARKER);
    this.#binary.encodeSegment(type, segment, value, frames);
  }

  decodeSegment(type: IMessage, segment: MessageSegment, body: BinaryReader): unknown {
    MarkerPayloadCodec.#readMarker(body);

    return this.#binary.decodeSegment(type, segment, body);
  }

  encodeHandshake(handshake: IHandshake, kind: HandshakeValue, value: unknown, frames: BinaryWriter): void {
    frames.writeByte(MARKER);
    this.#binary.encodeHandshake(handshake, kind, value, frames);
  }

  decodeHandshake(handshake: IHandshake, kind: HandshakeValue, body: BinaryReader): unknown {
    MarkerPayloadCodec.#readMarker(body);

    return this.#binary.decodeHandshake(handshake, kind, body);
  }

  static #readMarker(body: BinaryReader): void {
    if (body.readByte() !== MARKER) throw new RangeError('the payload has no marker');
  }
}

export const MARKER_OPTIONS: ChannelOptions = { ...NO_CHECKS, codec: new MarkerPayloadCodec() };

export function createMarkerPair(calculatorOptions: ChannelOptions = MARKER_OPTIONS) {
  const ports = new MessageChannel();
  const calculator = new provider.CalculatorChannel(
    startTransport(new UntrackedPortDriver(ports.port2)),
    calculatorOptions
  );
  const user = new client.UserChannel(startTransport(new UntrackedPortDriver(ports.port1)), MARKER_OPTIONS);

  return { user, calculator, ports };
}
