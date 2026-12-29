import { BinaryReader } from '@typeport/typecast-binary';

import { ErrorCode, type Violation, MessageSegment, type IMessage } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import { ChannelError } from '@typeport/duplex-transport';
import { Fifo, type CommitListener } from '@typeport/duplex-transport/endpoint';
import type { Session } from '../../session/identity.js';

import { FinalEventKind, Inbox } from '../../streams/input/inbox.js';
import type { ResponseSource } from '../../streams/input/source.js';
import { INITIAL_CREDIT, ReceiveWindow } from '../../streams/input/window.js';
import { ItemWriter } from '../../streams/output/items.js';
import type { ItemBatchCursor, ItemTarget, StreamSink } from '../../streams/output/sink.js';
import { RequestStreamWriter } from '../../streams/request/writer.js';
import { ResponseStreamReader } from '../../streams/response/reader.js';
import { Validation } from '../validation.js';
import type { OutgoingHost } from './host.js';
import { OUTGOING_STATES, type OutgoingState } from './state.js';
import { CancelPendingState } from './states/cancellation.js';

export class OutgoingFlow implements ResponseSource, StreamSink, ItemTarget, CommitListener, EventListenerObject {
  readonly exchangeId: number;
  readonly type: IMessage;
  readonly inbox: Inbox | undefined;
  readonly outbox: ItemWriter | undefined;
  readonly #host: OutgoingHost;
  readonly #receiveWindow: ReceiveWindow | undefined;
  #state: OutgoingState = OUTGOING_STATES.queue;
  #sentItemCount = 0;
  #receivedItemCount = 0;
  #resolveResponse: ((value: unknown) => void) | undefined;
  #rejectResponse: ((error: Error) => void) | undefined;
  #signal: AbortSignal | undefined;
  #pendingDeliveries: Fifo<() => void> | undefined;

  constructor(host: OutgoingHost, exchangeId: number, type: IMessage) {
    this.#host = host;
    this.exchangeId = exchangeId;
    this.type = type;
    this.inbox = type.hasResponseStream ? new Inbox() : undefined;
    this.outbox = type.hasMessageStream ? new ItemWriter(this, host.metrics) : undefined;
    this.#receiveWindow = type.hasResponseStream
      ? new ReceiveWindow(host.settings.streamWindow, type.responseItemSize)
      : undefined;
  }

  getSenderHandle(): unknown {
    const response =
      this.inbox === undefined
        ? new Promise((resolve, reject) => ((this.#resolveResponse = resolve), (this.#rejectResponse = reject)))
        : new ResponseStreamReader(this, this.inbox);

    return this.outbox === undefined ? response : { stream: new RequestStreamWriter(this, this.outbox), response };
  }

  get hasOutcome(): boolean {
    return this.#state === OUTGOING_STATES.outcome;
  }

  get isAwaitingResponse(): boolean {
    return this.#state.isAwaitingResponse === true;
  }

  attachSignal(signal: AbortSignal): void {
    if (this.hasOutcome) return;
    this.#signal = signal;
    signal.addEventListener('abort', this, { once: true });
  }

  startDispatch(): void {
    this.#state.startDispatch(this);
  }

  finishDispatch(): void {
    this.#state.finishDispatch(this);
  }

  beginDispatch(): void {
    this.#state = OUTGOING_STATES.dispatch;
  }

  handleCommit(): void {
    if (this.#state !== OUTGOING_STATES.dispatch) return;
    this.#state = OUTGOING_STATES.commit;
  }

  beginResponse(): void {
    this.#state = OUTGOING_STATES.responsePending;
    this.outbox?.grant(INITIAL_CREDIT);

    const window = this.#receiveWindow;

    if (window === undefined) return;

    const count = window.getInitialGrant();

    if (count === 0) return;
    this.#host.messages.writeResponseCredit(this.exchangeId, count, window);
  }

  handleResponse(segment: MessageSegment, body: BinaryReader, session: Session): void {
    this.#state.handleResponse(this, segment, body, session);
  }

  handleResponseItems(count: number, body: BinaryReader, session: Session): void {
    const buffer = body.buffer;
    const minor = body.minor;

    for (let index = 0; index < count; index++) {
      if (!this.isAwaitingResponse) return;

      const length = body.readLength();
      const start = body.offset;
      const end = start + length;

      body.offset = end;

      const itemReader = new BinaryReader(buffer, start, end);

      itemReader.minor = minor;
      this.#state.handleResponse(this, MessageSegment.ResponseItem, itemReader, session);
    }
  }

  handleRejection(code: ErrorCode, violation?: Violation): void {
    this.#state.handleRejection(this, code, violation);
  }

  receiveItem(value: unknown): void {
    if (!this.#host.dispatch.deferSettlement(this)) return this.inbox?.push(value);
    this.#deferItem(() => this.inbox?.push(value));
  }

  receiveItemError(error: ChannelError): void {
    if (!this.#host.dispatch.deferSettlement(this)) return this.cancelWith(error);
    this.#deferItem(() => this.cancelWith(error));
  }

  #deferItem(delivery: () => void): void {
    (this.#pendingDeliveries ??= new Fifo()).push(delivery);
    if (this.#state !== OUTGOING_STATES.responsePending) return;
    this.#state = OUTGOING_STATES.createDeliveryPending();
  }

  receiveFinal(delivery: () => void): void {
    this.#discardCredit();
    if (!this.#host.dispatch.deferSettlement(this)) return delivery();
    this.#state = OUTGOING_STATES.createDeliveryPending(delivery);
  }

  settle(): void {
    if (this.hasOutcome) {
      this.#pendingDeliveries = undefined;

      return;
    }

    const delivery = this.#pendingDeliveries?.shift();

    if (delivery === undefined) return this.#state.settleDelivery?.();
    delivery();
    if (this.#state === OUTGOING_STATES.commit) return;
    if (!this.isAwaitingResponse || this.#pendingDeliveries?.size !== 0) return;
    this.#state = OUTGOING_STATES.responsePending;
  }

  validateSegment(segment: MessageSegment, body: BinaryReader): void {
    const validates = this.#host.settings.validatesInput;

    Validation.prepareBody(validates, this.type.limit, body);
    if (segment === MessageSegment.ResponseItem) {
      Validation.validateItem(validates, this.type.responseItemRange, ++this.#receivedItemCount);
      this.#receiveWindow?.recordReceipt(body.unreadLength);
    } else if (segment === MessageSegment.ResponseEnd && this.type.hasResponseStream)
      Validation.validateEnd(validates, this.type.responseItemRange, this.#receivedItemCount);
  }

  handleCredit(count: number): void {
    this.#state.handleCredit(this, count);
  }

  cancel(code = ErrorCode.Cancellation): void {
    this.#state.cancel(this, code);
  }

  end(error: Error): void {
    this.#state.end(this, error);
  }

  handleEvent(): void {
    this.cancel();
  }

  ackItem(): void {
    // Buffered items can remain after their exchange completes.
    const window = this.#receiveWindow;

    if (!this.isAwaitingResponse || window === undefined) return;

    const count = window.ackItem();

    if (count === 0) return;
    this.#host.messages.writeResponseCredit(this.exchangeId, count, window);
  }

  writeItem(value: unknown): void {
    this.writeSegment(MessageSegment.MessageItem, value);
  }

  writeItems(cursor: ItemBatchCursor, maxCount: number): number | undefined {
    const error = this.writeError;

    if (error !== undefined) throw error;

    const validates = this.#host.settings.validatesOutput;
    let outcome: { count: number; deferredError: unknown } | undefined;

    try {
      outcome = this.#host.messages.writeMessageItems(
        this.exchangeId,
        this.type,
        maxCount,
        this,
        () => cursor.peek(),
        (offset) => Validation.validateItem(validates, this.type.messageItemRange, this.#sentItemCount + offset + 1),
        () => cursor.advance()
      );
    } catch (error) {
      if (ChannelError.isOverloadRejection(error)) this.#host.metrics?.recordOverloadReturn();
      if (error instanceof ChannelError && error.violation !== undefined) throw error;
      if (this.#host.messages.peerCloseReason === undefined) this.cancel();
      throw error;
    }

    if (outcome === undefined) return undefined;
    this.#sentItemCount += outcome.count;
    if (outcome.deferredError !== undefined) {
      const deferred = outcome.deferredError;

      if (ChannelError.isOverloadRejection(deferred)) this.#host.metrics?.recordOverloadReturn();
      if (!(deferred instanceof ChannelError && deferred.violation !== undefined)) {
        if (this.#host.messages.peerCloseReason === undefined) this.cancel();
      }

      throw deferred;
    }

    return outcome.count;
  }

  get writeError(): ChannelError | undefined {
    if (this.#state === OUTGOING_STATES.dispatch || this.isAwaitingResponse) return undefined;

    return this.outbox?.error ?? ChannelError.createChannelEnd(ErrorCode.ClosedChannel);
  }

  writeSegment(segment: MessageSegment, value: unknown): void {
    const error = this.writeError;

    if (error !== undefined) throw error;

    const validates = this.#host.settings.validatesOutput;

    if (segment === MessageSegment.MessageItem)
      Validation.validateItem(validates, this.type.messageItemRange, this.#sentItemCount + 1);
    else Validation.validateEnd(validates, this.type.messageItemRange, this.#sentItemCount);
    try {
      this.#host.messages.writeMessageSegment(this.exchangeId, this.type, segment, value, this);
    } catch (error) {
      if (ChannelError.isOverloadRejection(error)) this.#host.metrics?.recordOverloadReturn();
      if (error instanceof ChannelError && error.violation !== undefined) throw error;
      // Allow any earlier reply to settle before the peer's queued Close.
      if (this.#host.messages.peerCloseReason === undefined) this.cancel();
      throw error;
    }

    if (segment !== MessageSegment.MessageItem) return;
    this.#sentItemCount++;
  }

  cancelWith(error: ChannelError): void {
    const cancellation = new CancelPendingState();

    this.#state = cancellation;
    this.#discardCredit();
    this.#deliverError(error);
    if (this.#state !== cancellation) return;
    if (this.#host.messages.writeCancel(this.exchangeId, cancellation)) return;
    if (this.#state !== cancellation) return;
    this.finishCancellation();
  }

  finishCancellation(): void {
    this.#state = OUTGOING_STATES.outcome;
    this.#release();
  }

  completeWith(value: unknown): void {
    this.#state = OUTGOING_STATES.outcome;
    this.#release();
    this.outbox?.close();
    if (this.inbox === undefined) this.#resolveResponse?.(value);
    else this.inbox.end({ kind: FinalEventKind.Value, value });
  }

  failWith(error: Error): void {
    this.#state = OUTGOING_STATES.outcome;
    this.#discardCredit();
    this.#release();
    this.#deliverError(error);
  }

  #discardCredit(): void {
    const window = this.#receiveWindow;

    if (window === undefined || !window.isActive) return;
    // The first message item can end the session before beginResponse grants response credit.
    window.close();
    this.#host.messages.discardDeferredCredit(FrameKind.ResponseCredit, this.exchangeId);
  }

  #deliverError(error: Error): void {
    this.outbox?.fail(error instanceof ChannelError ? error : ChannelError.reject(ErrorCode.MalformedMessage));
    if (this.inbox === undefined) this.#rejectResponse?.(error);
    else this.inbox.end({ kind: FinalEventKind.Error, error });
  }

  #release(): void {
    this.#signal?.removeEventListener('abort', this);
    this.#signal = undefined;
    this.#host.activity.remove(this);
  }

  withdraw(): void {
    this.#host.messageQueue.withdraw(this);
  }
}
