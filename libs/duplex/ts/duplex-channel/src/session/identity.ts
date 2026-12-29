import { PendingEncoding, type SendSession } from '@typeport/duplex-strategy';
import { BinaryReader, type BinaryWriter } from '@typeport/typecast-binary';
import {
  ErrorCode,
  type Role,
  type MessageSegment,
  type AnyMessage,
  type IMessage,
  type VersionNumber
} from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import { FrameEncoder } from '@typeport/duplex-transport/endpoint';
import type { PayloadCodec } from '../codec/payload.js';

import type { InterceptResult, MessageCatalog } from './catalog.js';
import { CodecErrorConverter } from './codec.js';
import { NativeCatalog } from './native.js';

const PASS_INTERCEPT: InterceptResult = Object.freeze({ kind: 'pass' });

export class Session {
  readonly sendSession: SendSession;
  readonly #catalog: MessageCatalog;

  constructor(
    readonly core: VersionNumber,
    readonly protocol: VersionNumber,
    readonly codec: PayloadCodec,
    catalog: MessageCatalog = NativeCatalog.INSTANCE
  ) {
    this.#catalog = catalog;
    this.sendSession = Object.freeze({
      major: protocol.major,
      minor: protocol.minor,
      native: catalog.isNative
    });
  }

  get minor(): number {
    return this.sendSession.minor;
  }

  get packsItems(): boolean {
    return this.core.major >= 2 || this.core.minor >= 1;
  }

  writeMessage(
    frames: FrameEncoder,
    message: AnyMessage,
    exchangeId: number | undefined,
    declaredType = message.constructor as IMessage,
    requireCurrent?: () => void
  ): void {
    const { native } = this.sendSession;
    const remoteMessage = this.#catalog.convertOutboundMessage(declaredType, message);
    const type = native ? declaredType : (remoteMessage.constructor as IMessage);

    if (!native) requireCurrent?.();
    if (type.since > this.minor) throw ChannelError.createUnavailable();
    try {
      frames.writeMessage(type.id, exchangeId, this.codec, remoteMessage);
    } catch (error) {
      throw CodecErrorConverter.convertError(error);
    }
  }

  writePendingBody(
    frames: FrameEncoder,
    type: IMessage,
    body: Uint8Array,
    exchangeId: number | undefined,
    encoding: PendingEncoding.Copy | PendingEncoding.Encode,
    requireCurrent?: () => void
  ): void {
    if (this.sendSession.native && type.since > this.minor) throw ChannelError.createUnavailable();
    if (this.sendSession.native && encoding === PendingEncoding.Copy)
      return frames.writeEncodedMessage(type.id, exchangeId, body);

    const reader = new BinaryReader(body);
    const message = this.codec.decodeMessage(type, reader);

    reader.verifyEnd();
    requireCurrent?.();
    if (message.constructor !== type) throw ChannelError.createUnavailable();
    this.writeMessage(frames, message, exchangeId, type, requireCurrent);
  }

  writeSegment(
    writer: BinaryWriter,
    limit: number,
    segment: MessageSegment,
    exchangeId: number,
    type: IMessage,
    value: unknown
  ): void {
    const remoteType = this.#catalog.getRemoteType(type);
    const remoteValue = this.#catalog.convertOutbound(segment, type, value);

    try {
      FrameEncoder.writeSegmentTo(writer, limit, segment, exchangeId, this.codec, remoteType, remoteValue);
    } catch (error) {
      throw CodecErrorConverter.convertError(error);
    }
  }

  encodeSegmentBody(writer: BinaryWriter, segment: MessageSegment, type: IMessage, value: unknown): void {
    const remoteType = this.#catalog.getRemoteType(type);
    const remoteValue = this.#catalog.convertOutbound(segment, type, value);

    try {
      this.codec.encodeSegment(remoteType, segment, remoteValue, writer);
    } catch (error) {
      throw CodecErrorConverter.convertError(error);
    }
  }

  getRemoteType(inboundMessages: readonly (readonly IMessage[])[], role: Role, typeId: number): IMessage {
    const type = this.#catalog.selectMessages(inboundMessages)[role]?.[typeId];

    if (type === undefined) throw ChannelError.reject(ErrorCode.UnhandledMessage);

    return type;
  }

  get isNative(): boolean {
    return this.#catalog.isNative;
  }

  getLocalType(remoteType: IMessage): IMessage {
    return this.#catalog.getLocalType(remoteType);
  }

  decodeRawMessage(remoteType: IMessage, body: BinaryReader): AnyMessage {
    let message: AnyMessage;

    try {
      message = this.codec.decodeMessage(remoteType, body);
    } catch (error) {
      throw CodecErrorConverter.convertError(error);
    }

    body.verifyEnd();

    return message;
  }

  interceptInboundMessage(remoteType: IMessage, message: AnyMessage): InterceptResult {
    return this.#catalog.interceptInboundMessage?.(remoteType, message) ?? PASS_INTERCEPT;
  }

  convertInboundMessage(remoteType: IMessage, message: AnyMessage): AnyMessage {
    return this.#catalog.convertInboundMessage(remoteType, message);
  }

  readMessage(remoteType: IMessage, body: BinaryReader): AnyMessage {
    const message = this.decodeRawMessage(remoteType, body);

    return this.#catalog.convertInboundMessage(remoteType, message);
  }

  readSegment(segment: MessageSegment, type: IMessage, body: BinaryReader): unknown {
    const remoteType = this.#catalog.getSegmentType(segment, type);
    let value: unknown;

    try {
      value = this.codec.decodeSegment(remoteType, segment, body);
    } catch (error) {
      throw CodecErrorConverter.convertError(error);
    }

    body.verifyEnd();

    return this.#catalog.convertInbound(segment, remoteType, value);
  }
}
