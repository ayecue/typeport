import { BinaryReader } from '@typeport/typecast-binary';
import { ErrorCode } from '../definition.generated.js';
import { ChannelError } from '../errors.js';
import type { FrameEncoder } from '../frame/encoder.js';
import type { Role, VersionNumber } from '../protocol/index.js';
import { MessageSegment, type AnyMessage, type IMessage } from '../protocol/message.js';
import type { PayloadCodec } from '../protocol/payload-codec.js';
import type { MigrationPath } from './path.js';

export class Session {
  constructor(
    readonly core: VersionNumber,
    readonly protocol: VersionNumber,
    readonly codec: PayloadCodec,
    readonly migrationPath?: MigrationPath
  ) {}

  get minor(): number {
    return this.protocol.minor;
  }

  writeMessage(frames: FrameEncoder, message: AnyMessage, exchangeId: number | undefined): void {
    const path = this.migrationPath;
    const migratedMessage =
      path === undefined
        ? message
        : (path.migrateDown(MessageSegment.Message, message.constructor as IMessage, message) as AnyMessage);
    const type = migratedMessage.constructor as IMessage;

    if (type.since > this.minor) throw ChannelError.createUnavailable();
    try {
      frames.writeMessage(type.id, exchangeId, (writer) => this.codec.encodeMessage(migratedMessage, writer));
    } catch (error) {
      throw ChannelError.convertError(error);
    }
  }

  writePendingBody(
    frames: FrameEncoder,
    type: IMessage,
    body: Uint8Array,
    exchangeId: number | undefined,
    newestMinor: number
  ): void {
    if (this.migrationPath === undefined && this.minor >= newestMinor)
      frames.writeEncodedMessage(type.id, exchangeId, body);
    else this.writeMessage(frames, this.codec.decodeMessage(type, new BinaryReader(body)), exchangeId);
  }

  writeSegment(
    frames: FrameEncoder,
    segment: MessageSegment,
    exchangeId: number,
    type: IMessage,
    value: unknown
  ): void {
    const path = this.migrationPath;
    const migratedType = path === undefined ? type : path.getOldestType(type);
    const rewrittenValue = path === undefined ? value : path.migrateDown(segment, type, value);

    try {
      frames.writeSegment(segment, exchangeId, (writer) =>
        this.codec.encodeSegment(migratedType, segment, rewrittenValue, writer)
      );
    } catch (error) {
      throw ChannelError.convertError(error);
    }
  }

  getRemoteType(inboundMessages: readonly (readonly IMessage[])[], role: Role, typeId: number): IMessage {
    const type = (this.migrationPath?.oldestProtocol.messages ?? inboundMessages)[role]?.[typeId];

    if (type === undefined) throw ChannelError.reject(ErrorCode.UnhandledMessage);

    return type;
  }

  getLocalType(remoteType: IMessage): IMessage {
    return this.migrationPath === undefined ? remoteType : this.migrationPath.getNewestType(remoteType);
  }

  readMessage(remoteType: IMessage, body: BinaryReader): AnyMessage {
    const path = this.migrationPath;
    let message: AnyMessage;

    try {
      message = this.codec.decodeMessage(remoteType, body);
    } catch (error) {
      throw ChannelError.convertError(error);
    }

    body.verifyEnd();

    return path === undefined ? message : (path.migrateUp(MessageSegment.Message, remoteType, message) as AnyMessage);
  }

  readSegment(segment: MessageSegment, type: IMessage, body: BinaryReader): unknown {
    const path = this.migrationPath;
    const codecType = path === undefined || !Session.#isResponse(segment) ? type : path.getOldestType(type);
    let value: unknown;

    try {
      value = this.codec.decodeSegment(codecType, segment, body);
    } catch (error) {
      throw ChannelError.convertError(error);
    }

    body.verifyEnd();

    return path === undefined ? value : path.migrateUp(segment, codecType, value);
  }

  static #isResponse(segment: MessageSegment): boolean {
    return segment >= MessageSegment.ResponseStart;
  }
}
