import type { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import type { PayloadEncoder } from '@typeport/duplex-transport/endpoint';
import type { AnyMessage, IMessage, MessageSegment, HandshakeValue, IHandshake } from '@typeport/duplex-core';

/** Frames use duplex's binary layout with any codec. */
export interface PayloadCodec extends PayloadEncoder {
  decodeMessage(type: IMessage, body: BinaryReader): AnyMessage;
  decodeSegment(type: IMessage, segment: MessageSegment, body: BinaryReader): unknown;
  encodeHandshake(handshake: IHandshake, kind: HandshakeValue, value: unknown, frames: BinaryWriter): void;
  decodeHandshake(handshake: IHandshake, kind: HandshakeValue, body: BinaryReader): unknown;
}
