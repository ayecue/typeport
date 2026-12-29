import { BinaryReader } from '@typeport/typecast-binary';

import { ErrorCode, type Violation, MessageSegment, type AnyMessage, type IMessage } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '@typeport/duplex-transport';
import type { Session } from '../../session/identity.js';

import type { Work } from '@typeport/duplex-transport/endpoint';
import { HandlerContext, type RouteContext } from '../../router/context.js';
import { FinalEventKind, Inbox } from '../../streams/input/inbox.js';
import type { ItemSource } from '../../streams/input/source.js';
import { INITIAL_CREDIT, ReceiveWindow } from '../../streams/input/window.js';
import { ItemWriter } from '../../streams/output/items.js';
import type { ItemBatchCursor, ItemSink, ItemTarget } from '../../streams/output/sink.js';
import { RequestStreamReader } from '../../streams/request/reader.js';
import { ResponseStreamWriter } from '../../streams/response/writer.js';
import { Validation } from '../validation.js';
import type { IncomingHost } from './host.js';
import { RequestBody } from './request/body.js';
import { RequestHandler } from './request/handler.js';
import { INCOMING_STATES, type IncomingState } from './state.js';

export class IncomingFlow implements ItemSource, ItemSink, ItemTarget, Work {
  readonly exchangeId: number;
  readonly session: Session;
  readonly type: IMessage;
  readonly remoteType: IMessage;
  readonly inbox: Inbox | undefined;
  readonly itemWriter: ItemWriter | undefined;
  readonly routeContext: RouteContext;
  deadline: number | undefined;
  readonly #timeout: number | undefined;
  readonly #host: IncomingHost;
  readonly #receiveWindow: ReceiveWindow | undefined;
  #state: IncomingState = INCOMING_STATES.ready;
  #body: BinaryReader | undefined;
  #earlySegments: [MessageSegment, BinaryReader][] | undefined;
  #sentItemCount = 0;
  #receivedItemCount = 0;
  #abortController: AbortController | undefined;
  #abortState = false;
  #hasResponseBuilder = false;
  #pendingBuild: (() => void) | undefined;
  #rejectBuild: ((error: Error) => void) | undefined;
  #pendingWrite: (() => void) | undefined;

  constructor(
    host: IncomingHost,
    session: Session,
    exchangeId: number,
    type: IMessage,
    remoteType: IMessage,
    timeout: number | undefined,
    body: BinaryReader
  ) {
    this.#host = host;
    this.#body = body;
    this.#timeout = timeout;
    if (timeout !== undefined) {
      this.deadline = host.deadlines.getTime() + timeout;
      host.deadlines.scheduleDeadline(this.deadline);
    }

    this.session = session;
    this.exchangeId = exchangeId;
    this.type = type;
    this.remoteType = remoteType;
    this.inbox = type.hasMessageStream ? new Inbox() : undefined;
    this.#receiveWindow = type.hasMessageStream
      ? new ReceiveWindow(host.settings.streamWindow, type.messageItemSize)
      : undefined;
    this.itemWriter = type.hasResponseStream ? new ItemWriter(this, host.metrics) : undefined;
    this.itemWriter?.grant(INITIAL_CREDIT);

    const incomingStream = this.inbox === undefined ? undefined : new RequestStreamReader(this, this.inbox);
    const responseWriter =
      this.itemWriter === undefined
        ? undefined
        : new ResponseStreamWriter(this, this.itemWriter, type.hasResponseStart);

    this.routeContext = new HandlerContext(incomingStream, responseWriter, this);
  }

  respondWith<T>(build: () => T): Promise<T> {
    if (this.#hasResponseBuilder || this.#state !== INCOMING_STATES.busy)
      return Promise.reject(ChannelError.reject(ErrorCode.Cancellation));
    this.#hasResponseBuilder = true;

    return new Promise<T>((resolve, reject) => {
      const tryBuild = () => {
        const { capacity } = this.#host;
        const hasBuildSlot = capacity.tryAcquireBuildSlot();

        // Acquiring the slot writes deferred frames first, and the driver can deliver a cancellation meanwhile.
        if (this.#state !== INCOMING_STATES.busy) {
          if (hasBuildSlot) capacity.releaseBuildSlot();

          return reject(ChannelError.reject(ErrorCode.Cancellation));
        }

        if (!hasBuildSlot) {
          this.#pendingBuild = tryBuild;
          this.#rejectBuild = reject;
          capacity.requestBuildSlot();

          return;
        }

        this.#pendingBuild = undefined;
        this.#rejectBuild = undefined;
        try {
          resolve(build());
        } catch (error) {
          reject(error);
        } finally {
          capacity.releaseBuildSlot();
        }
      };

      tryBuild();
    });
  }

  /** Returns true if the response can't be written now. Preparing the write can end the flow, which drops the response. */
  deferResponseWrite(segment: MessageSegment, value: unknown): boolean {
    this.#discardCredit();

    // Other channels can consume capacity while the handler awaits its result.
    const canWrite = this.#host.capacity.prepareResponseWrite();

    if (this.#state !== INCOMING_STATES.busy) return true;
    if (canWrite) return false;
    this.#pendingWrite = () => this.handleReturn(segment, value);
    this.#host.capacity.requestCapacity();

    return true;
  }

  resumeBuilder(): boolean {
    if (this.#pendingBuild === undefined) return false;
    this.#pendingBuild();

    return true;
  }

  get hasPendingWrite(): boolean {
    return this.#pendingWrite !== undefined;
  }

  get hasPendingBuilder(): boolean {
    return this.#pendingBuild !== undefined;
  }

  resumeWrite(): void {
    const retry = this.#pendingWrite;

    this.#pendingWrite = undefined;
    retry?.();
  }

  #clearPendingResponse(): void {
    this.#pendingWrite = undefined;
    this.#pendingBuild = undefined;
    this.#rejectBuild?.(ChannelError.reject(ErrorCode.Cancellation));
    this.#rejectBuild = undefined;
  }

  get signal(): AbortSignal {
    if (this.#abortController === undefined) {
      this.#abortController = new AbortController();
      if (this.#abortState) this.#abortController.abort();
    }

    return this.#abortController.signal;
  }

  prepareDispatch(readsPaused: boolean): boolean {
    if (this.#state !== INCOMING_STATES.ready || this.inbox !== undefined || this.itemWriter !== undefined) return true;
    if (this.#host.capacity.prepareResponseWrite() || this.#state !== INCOMING_STATES.ready) return true;
    if (!readsPaused) return false;
    this.rejectBeforeDispatch(ErrorCode.Overload);

    return true;
  }

  proceed(): void {
    this.#host.inputBudget.releaseInput();
    this.#state.proceed(this);
  }

  readMessage(): void {
    const body = this.#body!;

    this.#body = undefined;

    const { session } = this;

    if (!this.#host.sessions.isActive(session)) return;

    let message: AnyMessage;

    if (session.isNative) {
      try {
        message = RequestBody.readMessage(session, this.remoteType, body, this.#host.settings.validatesInput);
      } catch (error) {
        return this.#rejectBusy(error);
      }
    } else {
      const migrated = this.#readMigratedMessage(session, body);

      if (migrated === undefined) return;
      message = migrated;
    }

    // The codec can run user code that ends the flow.
    if (this.#state !== INCOMING_STATES.busy) return;
    this.#grantInitialCredit();
    if (this.#state !== INCOMING_STATES.busy) return;
    RequestHandler.handle(this, this.#host.router, message);

    const earlySegments = this.#earlySegments;

    if (earlySegments === undefined) return;
    this.#earlySegments = undefined;
    for (const [segment, body] of earlySegments)
      if (this.#state === INCOMING_STATES.busy) this.readSegment(segment, body, session);
  }

  #readMigratedMessage(session: Session, body: BinaryReader): AnyMessage | undefined {
    let rawMessage: AnyMessage;

    try {
      rawMessage = RequestBody.decodeRawMessage(session, this.remoteType, body, this.#host.settings.validatesInput);
    } catch (error) {
      this.#rejectBusy(error);

      return undefined;
    }

    if (this.#state !== INCOMING_STATES.busy) return undefined;

    const intercepted = session.interceptInboundMessage(this.remoteType, rawMessage);

    if (intercepted.kind !== 'pass') {
      if (this.#state !== INCOMING_STATES.busy) return undefined;
      this.#applyIntercepted(intercepted);

      return undefined;
    }

    try {
      return session.convertInboundMessage(this.remoteType, rawMessage);
    } catch (error) {
      this.#rejectBusy(error);

      return undefined;
    }
  }

  #applyIntercepted(intercepted: Exclude<ReturnType<Session['interceptInboundMessage']>, { kind: 'pass' }>): void {
    switch (intercepted.kind) {
      case 'handled':
        return this.complete();
      case 'reject':
        return this.handleReject(intercepted.code);
      case 'respondEnd':
        return this.handleReturn(MessageSegment.ResponseEnd, intercepted.value);
      case 'respondFailure':
        return this.handleReturn(MessageSegment.Failure, intercepted.value);
      case 'respondStream':
        return this.#deliverInterceptedStream(intercepted.start, intercepted.items, intercepted.end);
    }
  }

  readSegment(segment: MessageSegment, body: BinaryReader, session: Session): void {
    const inbox = this.inbox;

    if (inbox === undefined) return;

    let value: unknown;

    try {
      this.validateSegment(segment, body);
      value = session.readSegment(segment, this.remoteType, body);
    } catch (error) {
      return this.#rejectBusy(error);
    }

    if (this.#state !== INCOMING_STATES.busy) return;

    if (segment === MessageSegment.MessageEnd) {
      inbox.end({ kind: FinalEventKind.Value, value });
      this.#discardCredit();
    } else inbox.push(value);
  }

  storeEarlySegment(segment: MessageSegment, body: BinaryReader): void {
    (this.#earlySegments ??= []).push([segment, body.getRemainderReader()]);
  }

  #grantInitialCredit(): void {
    const window = this.#receiveWindow;

    if (window === undefined) return;

    const count = window.getInitialGrant();

    if (count === 0) return;
    this.#host.responses.writeMessageCredit(this.session, this.exchangeId, count, window);
  }

  /** A flow of the next session can have the same exchange ID. */
  #discardCredit(): void {
    const window = this.#receiveWindow;

    if (window === undefined) return;
    window.close();
    if (!this.#host.sessions.isActive(this.session)) return;
    this.#host.responses.discardDeferredCredit(FrameKind.MessageCredit, this.exchangeId);
  }

  handleSegment(segment: MessageSegment, body: BinaryReader, session: Session): void {
    this.#state.handleSegment(this, segment, body, session);
  }

  handleMessageItems(count: number, body: BinaryReader, session: Session): void {
    const buffer = body.buffer;
    const minor = body.minor;

    for (let index = 0; index < count; index++) {
      if (this.#state !== INCOMING_STATES.ready && this.#state !== INCOMING_STATES.busy) return;

      const length = body.readLength();
      const start = body.offset;
      const end = start + length;

      body.offset = end;

      const itemReader = new BinaryReader(buffer, start, end);

      itemReader.minor = minor;
      this.#state.handleSegment(this, MessageSegment.MessageItem, itemReader, session);
    }
  }

  handleCredit(count: number): void {
    this.#state.handleCredit(this, count);
  }

  cancel(): void {
    this.#state.cancel(this);
  }

  end(reason: ErrorCode): void {
    this.#state.end(this, reason);
  }

  handleReturn(segment: MessageSegment, value: unknown): void {
    this.#state.handleReturn(this, segment, value);
  }

  handleReject(code: ErrorCode, violation?: Violation): void {
    this.#state.handleReject(this, code, violation);
  }

  complete(): void {
    this.#enter(INCOMING_STATES.complete);
  }

  #enter(state: IncomingState): void {
    if (this.#state === INCOMING_STATES.ready && state !== INCOMING_STATES.ready) this.#host.activity.handleBusy(this);
    this.#state = state;
  }

  tryHandle(): boolean {
    if (!this.#host.activity.canHandle()) return false;
    this.#enter(INCOMING_STATES.busy);

    return true;
  }

  ackItem(): void {
    const window = this.#receiveWindow;

    if (window === undefined || this.#state !== INCOMING_STATES.busy) return;

    const count = window.ackItem();

    if (count === 0) return;
    this.#host.responses.writeMessageCredit(this.session, this.exchangeId, count, window);
  }

  refreshDeadline(): void {
    if (this.#timeout === undefined) return;

    const suspended = this.deadline === undefined;

    if (suspended && this.itemWriter?.isWaitingForCredit) return;
    this.deadline = this.#host.deadlines.getTime() + this.#timeout;
    if (!suspended) return;
    this.#host.deadlines.scheduleDeadline(this.deadline);
  }

  handleDeadline(): void {
    if (this.itemWriter?.isWaitingForCredit === true) {
      // Grant writes the pending item synchronously. That activity starts the next interval.
      this.deadline = undefined;

      return;
    }

    if (this.#state === INCOMING_STATES.busy) this.rejectAndCancel(ErrorCode.Timeout);
    else if (this.#state === INCOMING_STATES.ready) this.rejectBeforeDispatch(ErrorCode.Timeout);
  }

  writeItem(value: unknown): void {
    this.writeSegment(MessageSegment.ResponseItem, value);
  }

  writeItems(cursor: ItemBatchCursor, maxCount: number): number | undefined {
    const error = this.writeError;

    if (error !== undefined) throw error;
    this.refreshDeadline();

    const validates = this.#host.settings.validatesOutput;
    let outcome: { count: number; deferredError: unknown } | undefined;

    try {
      outcome = this.#host.responses.writeResponseItems(
        this.session,
        this.exchangeId,
        this.type,
        maxCount,
        this,
        () => {
          const next = cursor.peek();

          if (next.hasItem) {
            const writeError = this.writeError;

            if (writeError !== undefined) throw writeError;
            this.refreshDeadline();
          }

          return next;
        },
        (offset) => Validation.validateItem(validates, this.type.responseItemRange, this.#sentItemCount + offset + 1),
        () => cursor.advance()
      );
    } catch (error) {
      if (ChannelError.isOverloadRejection(error)) this.#host.metrics?.recordOverloadReturn();
      this.#rejectBusy(error);
      throw error;
    }

    if (outcome === undefined) return undefined;
    this.#sentItemCount += outcome.count;
    if (outcome.deferredError !== undefined) {
      const deferred = outcome.deferredError;

      if (ChannelError.isOverloadRejection(deferred)) this.#host.metrics?.recordOverloadReturn();
      this.#rejectBusy(deferred);
      throw deferred;
    }

    return outcome.count;
  }

  get writeError(): ChannelError | undefined {
    if (this.#state === INCOMING_STATES.busy) return undefined;

    return this.itemWriter?.error ?? ChannelError.reject(ErrorCode.Cancellation);
  }

  writeSegment(segment: MessageSegment, value: unknown): void {
    const error = this.writeError;

    if (error !== undefined) throw error;
    this.refreshDeadline();
    try {
      this.#validateOutput(segment);
      this.#host.responses.writeResponseSegment(this.session, this.exchangeId, this.type, segment, value, this);
    } catch (error) {
      if (ChannelError.isOverloadRejection(error)) this.#host.metrics?.recordOverloadReturn();
      this.#rejectBusy(error);
      throw error;
    }

    if (segment !== MessageSegment.ResponseItem) return;
    this.#sentItemCount++;
  }

  #validateOutput(segment: MessageSegment): void {
    const validates = this.#host.settings.validatesOutput;

    if (segment === MessageSegment.ResponseItem)
      Validation.validateItem(validates, this.type.responseItemRange, this.#sentItemCount + 1);
    else if (segment === MessageSegment.ResponseEnd && this.type.hasResponseStream)
      Validation.validateEnd(validates, this.type.responseItemRange, this.#sentItemCount);
  }

  rejectAndCancel(code: ErrorCode, violation?: Violation): void {
    this.#enter(INCOMING_STATES.cancellation);
    this.abort(violation === undefined ? ChannelError.reject(code) : ChannelError.createInvalid(violation));
    this.finish();
    this.reject(code, violation);
  }

  /** No handler can return a result anymore, so the flow completes. */
  rejectBeforeDispatch(code: ErrorCode): void {
    this.rejectAndCancel(code);
    this.complete();
  }

  #rejectBusy(error: unknown): void {
    if (this.#state !== INCOMING_STATES.busy) return;
    if (!(error instanceof ChannelError)) return this.rejectAndCancel(ErrorCode.MalformedMessage);
    this.rejectAndCancel(error.code ?? ErrorCode.MalformedMessage, error.violation);
  }

  validateSegment(segment: MessageSegment, body: BinaryReader): void {
    const validates = this.#host.settings.validatesInput;

    Validation.prepareBody(validates, this.type.limit, body);
    if (segment !== MessageSegment.MessageItem)
      return Validation.validateEnd(validates, this.type.messageItemRange, this.#receivedItemCount);
    Validation.validateItem(validates, this.type.messageItemRange, ++this.#receivedItemCount);
    this.#receiveWindow?.recordReceipt(body.unreadLength);
  }

  abort(error: ChannelError): void {
    this.#clearPendingResponse();
    this.#receiveWindow?.close();
    this.#abortState = true;
    this.#abortController?.abort();
    this.itemWriter?.fail(error);
    this.inbox?.end({ kind: FinalEventKind.Error, error });
  }

  finish(): void {
    this.#clearPendingResponse();
    this.itemWriter?.close();
    this.#discardCredit();
    this.#host.activity.remove(this);
    this.#host.dispatch.resumeDispatch();
  }

  respond(segment: MessageSegment, value: unknown): void {
    try {
      this.#validateOutput(segment);
      // Final responses have already left the active flow table. Only the session can still end.
      this.#host.responses.writeResponseSegment(this.session, this.exchangeId, this.type, segment, value, undefined);
    } catch (error) {
      if (!(error instanceof ChannelError)) return this.reject(ErrorCode.MalformedMessage);
      this.reject(error.code ?? ErrorCode.MalformedMessage, error.violation);
    }
  }

  reject(code: ErrorCode, violation?: Violation): void {
    this.#host.responses.writeRejection(this.session, this.exchangeId, code, violation);
  }

  #deliverInterceptedStream(start: unknown, items: readonly unknown[], end: unknown): void {
    if (start !== undefined) this.writeSegment(MessageSegment.ResponseStart, start);
    for (const item of items) {
      if (this.#state !== INCOMING_STATES.busy) return;
      this.writeSegment(MessageSegment.ResponseItem, item);
    }

    if (this.#state !== INCOMING_STATES.busy) return;
    this.handleReturn(MessageSegment.ResponseEnd, end);
  }
}
