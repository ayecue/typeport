import type { Bundle } from '@typeport/duplex-strategy';
import { BinaryWriter } from '@typeport/typecast-binary';

import { ErrorCode, type Violation, type IMessage, MessageSegment } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '@typeport/duplex-transport';
import {
  type Control,
  FrameEncoder,
  NO_LIMIT,
  type WritePermit,
  type EndpointRegistration,
  type CommitListener
} from '@typeport/duplex-transport/endpoint';

import type { Session } from '../session/identity.js';

import type { Connection } from '../connection/lifecycle.js';
import type { ControlTransition } from '../connection/state.js';
import type { RemoteClose } from '../input/close.js';
import type { ChannelSettings } from '../configuration/settings.js';
import type { StreamWriteState } from '../streams/output/sink.js';
import { CancelFrame } from './exchange/cancel.js';
import { CreditFrame, type CreditKind } from './exchange/credit.js';
import type { DeferrableFrame } from './exchange/contracts/frame.js';
import type { FrameLifetime } from './exchange/contracts/lifetime.js';
import { ExchangeFrameQueue } from './exchange/queue.js';
import { RejectionFrame } from './exchange/rejection.js';

const NO_TRANSITION: ControlTransition = { isCurrent: () => true, apply: () => undefined };

type OutputAccess = Pick<
  EndpointRegistration['writer'],
  'tryBegin' | 'tryWriteSegment' | 'tryWriteStreamItem' | 'release' | 'requestCapacity'
>;

/** Writes a channel's frames in order. Frames deferred by an overload precede any other. */
export class ChannelOutput {
  readonly #settings: ChannelSettings;
  readonly #transport: OutputAccess;
  readonly #connection: Connection;
  readonly #remoteClose: RemoteClose;
  #deferredFrames: ExchangeFrameQueue | undefined;
  #waitingForCapacity = false;

  constructor(settings: ChannelSettings, transport: OutputAccess, connection: Connection, remoteClose: RemoteClose) {
    this.#settings = settings;
    this.#transport = transport;
    this.#connection = connection;
    this.#remoteClose = remoteClose;
  }

  get peerCloseReason(): ErrorCode | undefined {
    return this.#remoteClose.reason;
  }

  canWriteSession(session: Session): boolean {
    return (
      this.#connection.isActive(session) && !this.#remoteClose.isPending && this.#connection.writeFailure === undefined
    );
  }

  get hasDeferredFrames(): boolean {
    return this.#deferredFrames !== undefined && this.#deferredFrames.size > 0;
  }

  requestCapacity(): void {
    this.#waitingForCapacity = true;
    this.#transport.requestCapacity();
  }

  takeCapacityRequest(): boolean {
    const wasWaiting = this.#waitingForCapacity;

    this.#waitingForCapacity = false;

    return wasWaiting;
  }

  tryBeginPending(session: Session, bundle: Bundle): WritePermit | undefined {
    if (!this.flushDeferredFrames() || !this.canWriteSession(session)) return undefined;

    return this.#transport.tryBegin(this.#connection.activeId!, bundle, session.minor, this.#settings.maxMessage, true);
  }

  /** Fails once the session ended, even if a later one has the same connection ID. */
  #prepareFrame(session: Session): void {
    const isFlushed = this.flushDeferredFrames();

    this.requireSession(session);
    if (!isFlushed) throw ChannelError.reject(ErrorCode.Overload);
  }

  beginFrame(session: Session, bundle: Bundle, validates = false, limit = NO_LIMIT): WritePermit {
    this.#prepareFrame(session);

    const permit = this.#transport.tryBegin(
      this.#connection.activeId!,
      bundle,
      session.minor,
      this.#settings.maxMessage
    );

    // A capacity probe can close or replace the session even when it returns no permit.
    if (!this.canWriteSession(session)) {
      permit?.discard();
      throw this.#createWriteError(session);
    }

    if (!permit) throw ChannelError.reject(ErrorCode.Overload);

    permit.encoder.validate(validates, limit);

    return permit;
  }

  /** A codec can receive a peer Close before the channel dispatches it. */
  commitFrame(permit: WritePermit, session: Session, isStream = false, listener?: CommitListener): void {
    if (this.canWriteSession(session)) return permit.commit(isStream, listener);
    permit.discard();
    throw this.#createWriteError(session);
  }

  requireSession(session: Session): void {
    if (!this.canWriteSession(session)) throw this.#createWriteError(session);
  }

  /** Revalidate the attempt after the driver's capacity callback and before committing the control. */
  writeControl(
    control: Control,
    connection: number | undefined,
    transition = NO_TRANSITION,
    minor = this.#connection.session?.core.minor ?? BinaryWriter.NEWEST_MINOR
  ): boolean {
    const state = this.#connection.state;

    const permit = this.#transport.tryBegin(connection, this.#settings.bundle, minor, NO_LIMIT);

    if (!permit) return false;
    try {
      if (!this.#connection.isCurrent(state) || !transition.isCurrent()) return false;
      permit.encoder.writeControl(control);
      if (!this.#connection.isCurrent(state) || !transition.isCurrent()) return false;

      return permit.commitWith(() => transition.apply());
    } finally {
      permit.discard();
    }
  }

  writeMessageSegment(
    exchangeId: number,
    type: IMessage,
    segment: MessageSegment,
    value: unknown,
    writeState: StreamWriteState
  ): void {
    const { session } = this.#connection;

    if (session === undefined) throw this.#connection.createSessionEnd();
    this.#writeSegment(session, exchangeId, type, segment, value, writeState);
  }

  writeMessageItems(
    exchangeId: number,
    type: IMessage,
    maxCount: number,
    writeState: StreamWriteState,
    peekItem: () => { hasItem: boolean; value: unknown },
    validateItem: (offset: number) => void,
    acceptItem: () => void
  ): { count: number; deferredError: unknown } | undefined {
    const { session } = this.#connection;

    if (session === undefined) throw this.#connection.createSessionEnd();
    if (!session.packsItems) return undefined;

    return this.#writePackedItems(
      session,
      exchangeId,
      type,
      MessageSegment.MessageItem,
      maxCount,
      writeState,
      peekItem,
      validateItem,
      acceptItem
    );
  }

  writeResponseSegment(
    session: Session,
    exchangeId: number,
    type: IMessage,
    segment: MessageSegment,
    value: unknown,
    writeState: StreamWriteState | undefined
  ): void {
    this.requireSession(session);
    this.#writeSegment(session, exchangeId, type, segment, value, writeState);
  }

  writeResponseItems(
    session: Session,
    exchangeId: number,
    type: IMessage,
    maxCount: number,
    writeState: StreamWriteState,
    peekItem: () => { hasItem: boolean; value: unknown },
    validateItem: (offset: number) => void,
    acceptItem: () => void
  ): { count: number; deferredError: unknown } | undefined {
    this.requireSession(session);
    if (!session.packsItems) return undefined;

    return this.#writePackedItems(
      session,
      exchangeId,
      type,
      MessageSegment.ResponseItem,
      maxCount,
      writeState,
      peekItem,
      validateItem,
      acceptItem
    );
  }

  writeRejection(session: Session, exchangeId: number, code: ErrorCode, violation?: Violation): void {
    this.#writeOrDefer(session, new RejectionFrame(exchangeId, code, violation));
  }

  writeResponseCredit(exchangeId: number, count: number, lifetime: FrameLifetime): void {
    const { session } = this.#connection;

    if (session === undefined) return;
    this.#writeOrDefer(session, new CreditFrame(FrameKind.ResponseCredit, exchangeId, count, lifetime));
  }

  writeMessageCredit(session: Session, exchangeId: number, count: number, lifetime: FrameLifetime): void {
    this.#writeOrDefer(session, new CreditFrame(FrameKind.MessageCredit, exchangeId, count, lifetime));
  }

  writeCancel(exchangeId: number, lifetime: FrameLifetime): boolean {
    const { session } = this.#connection;

    if (session === undefined || this.#remoteClose.isPending) return false;
    this.#writeOrDefer(session, new CancelFrame(exchangeId, lifetime));

    return true;
  }

  discardDeferredCredit(kind: CreditKind, exchangeId: number): void {
    this.#deferredFrames?.discardCredit(kind, exchangeId);
  }

  /** Returns false if frames remain until the transport has capacity, or if the session ended. */
  flushDeferredFrames(): boolean {
    const deferredFrames = this.#deferredFrames;

    if (deferredFrames === undefined || deferredFrames.size === 0) return true;

    const { session } = this.#connection;

    if (session === undefined) return true;

    while (deferredFrames.size > 0) {
      if (!this.canWriteSession(session)) return false;

      const permit = this.#tryBeginExchange(session);

      if (!this.canWriteSession(session) || deferredFrames.size === 0) {
        permit?.discard();
        break;
      }

      if (!permit) {
        this.requestCapacity();

        return false;
      }

      const frame = deferredFrames.shift()!;

      if (frame.lifetime?.isActive === false) permit.discard();
      else this.#writeDeferrableFrame(permit, session, frame);
    }

    return this.canWriteSession(session);
  }

  release(connection: number): void {
    this.#transport.release(connection);
  }

  clear(): void {
    this.#deferredFrames?.clear();
    this.#deferredFrames = undefined;
    this.#waitingForCapacity = false;
  }

  /** A pending Close precedes the transport's end, but can belong to a later session than the write. */
  #createWriteError(session: Session): ChannelError {
    const reason = this.#connection.isActive(session) ? this.peerCloseReason : undefined;

    return reason === undefined ? this.#connection.createSessionEnd(session) : ChannelError.createChannelEnd(reason);
  }

  #tryBeginExchange(session: Session): WritePermit | undefined {
    const { bundle, maxMessage } = this.#settings;

    return this.#transport.tryBegin(this.#connection.activeId!, bundle, session.minor, maxMessage, true);
  }

  #writeOrDefer(session: Session, frame: DeferrableFrame): void {
    if (!this.canWriteSession(session)) return;

    const isFlushed = this.flushDeferredFrames();

    if (!this.canWriteSession(session)) return;

    const permit = isFlushed ? this.#tryBeginExchange(session) : undefined;

    if (!this.canWriteSession(session) || frame.lifetime?.isActive === false) return permit?.discard();
    if (permit) return this.#writeDeferrableFrame(permit, session, frame);

    const deferredFrames = (this.#deferredFrames ??= new ExchangeFrameQueue(this.#settings.limits.readyItems));

    if (!frame.defer(deferredFrames)) return this.#connection.close(ErrorCode.Overload);
    this.requestCapacity();
  }

  #writeDeferrableFrame(permit: WritePermit, session: Session, frame: DeferrableFrame): void {
    try {
      frame.write(permit.encoder);
    } catch (error) {
      permit.discard();
      throw error;
    }

    if (!this.canWriteSession(session) || frame.lifetime?.isActive === false) return permit.discard();

    try {
      permit.commit(frame.isStream);
    } catch (error) {
      if (!(error instanceof ChannelError) || error.code !== ErrorCode.Overload) throw error;
      // The peer cannot make progress without this rejection, credit or cancellation.
      if (this.#connection.isActive(session)) this.#connection.close(ErrorCode.Overload);
    }
  }

  #writeSegment(
    session: Session,
    exchangeId: number,
    type: IMessage,
    segment: MessageSegment,
    value: unknown,
    writeState: StreamWriteState | undefined
  ): void {
    const { bundle, validates } = this.#settings;
    const limit = this.#settings.getBodyLimit(type);

    this.#prepareFrame(session);

    // Both the driver's capacity probe and reading the codec's bytes can settle this exchange.
    const verify = () => {
      const error = writeState?.writeError;

      if (error !== undefined) throw error;
      this.requireSession(session);
    };

    const itemKind = ChannelOutput.#mapStreamItemKind(segment);

    const didWrite =
      session.packsItems && itemKind !== undefined
        ? this.#transport.tryWriteStreamItem(
            this.#connection.activeId!,
            bundle,
            session.minor,
            this.#settings.maxMessage,
            itemKind,
            exchangeId,
            (writer) => {
              verify();
              writer.validate(validates);
              session.encodeSegmentBody(writer, segment, type, value);
              FrameEncoder.enforceLimit(writer, 0, limit);
            },
            verify
          )
        : this.#transport.tryWriteSegment(
            this.#connection.activeId!,
            bundle,
            session.minor,
            this.#settings.maxMessage,
            (writer) => {
              verify();
              writer.validate(validates);
              session.writeSegment(writer, limit, segment, exchangeId, type, value);

              return type.hasMessageStream || type.hasResponseStream;
            },
            verify
          );

    if (didWrite) return;
    verify();
    throw ChannelError.reject(ErrorCode.Overload);
  }

  static #mapStreamItemKind(segment: MessageSegment): FrameKind.MessageItem | FrameKind.ResponseItem | undefined {
    if (segment === MessageSegment.MessageItem) return FrameKind.MessageItem;
    if (segment === MessageSegment.ResponseItem) return FrameKind.ResponseItem;

    return undefined;
  }

  #writePackedItems(
    session: Session,
    exchangeId: number,
    type: IMessage,
    segment: MessageSegment.MessageItem | MessageSegment.ResponseItem,
    maxCount: number,
    writeState: StreamWriteState,
    peekItem: () => { hasItem: boolean; value: unknown },
    validateItem: (offset: number) => void,
    acceptItem: () => void
  ): { count: number; deferredError: unknown } {
    const { bundle, validates, maxMessage } = this.#settings;
    const limit = this.#settings.getBodyLimit(type);
    const itemKind = segment === MessageSegment.MessageItem ? FrameKind.MessageItem : FrameKind.ResponseItem;

    this.#prepareFrame(session);

    const verify = () => {
      const error = writeState.writeError;

      if (error !== undefined) throw error;
      this.requireSession(session);
    };

    let result: { count: number; deferredError: unknown } = { count: 0, deferredError: undefined };

    const didWrite = this.#transport.tryWriteSegment(
      this.#connection.activeId!,
      bundle,
      session.minor,
      maxMessage,
      (writer) => {
        verify();
        writer.validate(validates);

        let offset = 0;

        result = FrameEncoder.writePackedItemsTo(
          writer,
          limit,
          maxMessage,
          itemKind,
          exchangeId,
          maxCount,
          (bodyWriter) => {
            const next = peekItem();

            if (!next.hasItem) return false;
            validateItem(offset);
            session.encodeSegmentBody(bodyWriter, segment, type, next.value);

            return true;
          },
          () => {
            acceptItem();
            offset++;
          }
        );

        return true;
      },
      verify
    );

    if (didWrite) return result;

    verify();
    throw ChannelError.reject(ErrorCode.Overload);
  }
}
