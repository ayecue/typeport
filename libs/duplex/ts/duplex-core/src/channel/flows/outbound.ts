import type { BinaryReader } from '@typeport/typecast-binary';
import { ErrorCode, FrameKind, type Violation } from '../../definition.generated.js';
import { ChannelError } from '../../errors.js';
import type { Session } from '../../migration/session.js';
import { MessageSegment, type IMessage } from '../../protocol/message.js';
import { Fifo } from '../streams/fifo.js';
import { FinalEventKind } from '../streams/inbox.js';
import { INITIAL_CREDIT } from '../../const.js';
import { Validation } from './validation.js';
import {
  ReceiveWindow,
  Inbox,
  Outbox,
  ResponseStream,
  StreamWriter,
  type ResponseSource,
  type StreamSink
} from '../streams/index.js';

export interface OutgoingHost {
  readonly streamWindow: number;
  readonly validatesInput: boolean;
  readonly validatesOutput: boolean;
  writeMessageSegment(exchangeId: number, type: IMessage, segment: MessageSegment, value: unknown): void;
  writeCancel(exchangeId: number): boolean;
  writeResponseCredit(exchangeId: number, count: number): void;
  discardDeferredCredit(kind: FrameKind.ResponseCredit, exchangeId: number): void;
  withdraw(flow: OutgoingFlow): boolean;
  release(flow: OutgoingFlow): void;
  deferSettlement(flow: OutgoingFlow): boolean;
}

export interface OutgoingState {
  startDispatch(flow: OutgoingFlow): void;
  finishDispatch(flow: OutgoingFlow): void;
  handleResponse(flow: OutgoingFlow, segment: MessageSegment, body: BinaryReader, session: Session): void;
  handleRejection(flow: OutgoingFlow, code: ErrorCode, violation: Violation | undefined): void;
  handleCredit(flow: OutgoingFlow, count: number): void;
  cancel(flow: OutgoingFlow, code: ErrorCode): void;
  end(flow: OutgoingFlow, error: Error): void;
}

class PendingState implements OutgoingState {
  startDispatch(flow: OutgoingFlow): void {
    flow.enter(UNSENT_STATE);
  }

  finishDispatch(flow: OutgoingFlow): void {
    UNSENT_STATE.finishDispatch(flow);
  }

  handleResponse(): void {}

  handleRejection(): void {}

  handleCredit(): void {}

  cancel(flow: OutgoingFlow, code: ErrorCode): void {
    flow.withdraw();
    flow.failWith(ChannelError.reject(code));
  }

  end(flow: OutgoingFlow, error: Error): void {
    flow.failWith(error);
  }
}

class UnsentState implements OutgoingState {
  startDispatch(): void {}

  finishDispatch(flow: OutgoingFlow): void {
    flow.enter(RESPONSE_PENDING_STATE);
    flow.outbox?.grant(INITIAL_CREDIT);
    flow.grantInitialCredit();
  }

  handleResponse(): void {}

  handleRejection(): void {}

  handleCredit(): void {}

  cancel(flow: OutgoingFlow, code: ErrorCode): void {
    flow.cancelWith(ChannelError.reject(code));
  }

  end(flow: OutgoingFlow, error: Error): void {
    flow.failWith(error);
  }
}

class ResponsePendingState implements OutgoingState {
  startDispatch(): void {}

  finishDispatch(): void {}

  handleResponse(flow: OutgoingFlow, segment: MessageSegment, body: BinaryReader, session: Session): void {
    let value: unknown;

    try {
      flow.validateSegment(segment, body);
      value = session.readSegment(segment, flow.type, body);
    } catch (error) {
      const failure = error instanceof ChannelError ? error : ChannelError.reject(ErrorCode.MalformedMessage);

      if (segment === MessageSegment.ResponseEnd || segment === MessageSegment.Failure)
        return flow.receiveFinal(() => flow.failWith(failure));

      return flow.receiveItemError(failure);
    }

    switch (segment) {
      case MessageSegment.ResponseStart:
        return flow.inbox?.start(value);
      case MessageSegment.ResponseItem:
        return flow.receiveItem(value);
      case MessageSegment.Failure:
        return flow.receiveFinal(() => flow.failWith(ChannelError.fail(value)));
      default:
        return flow.receiveFinal(() => flow.completeWith(value));
    }
  }

  handleRejection(flow: OutgoingFlow, code: ErrorCode, violation: Violation | undefined): void {
    const error = violation === undefined ? ChannelError.reject(code) : ChannelError.createInvalid(violation);

    flow.receiveFinal(() => flow.failWith(error));
  }

  handleCredit(flow: OutgoingFlow, count: number): void {
    flow.outbox?.grant(count);
  }

  cancel(flow: OutgoingFlow, code: ErrorCode): void {
    flow.cancelWith(ChannelError.reject(code));
  }

  end(flow: OutgoingFlow, error: Error): void {
    flow.failWith(error);
  }
}

class CancelPendingState implements OutgoingState {
  startDispatch(): void {}

  finishDispatch(): void {}

  handleResponse(flow: OutgoingFlow, segment: MessageSegment): void {
    if (segment !== MessageSegment.ResponseEnd && segment !== MessageSegment.Failure) return;
    flow.receiveFinal(() => {
      flow.enter(OUTCOME_STATE);
      flow.release();
    });
  }

  handleRejection(flow: OutgoingFlow): void {
    flow.receiveFinal(() => {
      flow.enter(OUTCOME_STATE);
      flow.release();
    });
  }

  handleCredit(): void {}

  cancel(): void {}

  end(flow: OutgoingFlow): void {
    flow.enter(OUTCOME_STATE);
    flow.release();
  }
}

class DeliveryPendingState implements OutgoingState {
  constructor(private readonly delivery?: () => void) {}

  get isFinal(): boolean {
    return this.delivery !== undefined;
  }

  startDispatch(): void {}

  finishDispatch(): void {}

  handleResponse(flow: OutgoingFlow, segment: MessageSegment, body: BinaryReader, session: Session): void {
    if (this.delivery !== undefined) return;
    RESPONSE_PENDING_STATE.handleResponse(flow, segment, body, session);
  }

  handleRejection(flow: OutgoingFlow, code: ErrorCode, violation: Violation | undefined): void {
    if (this.delivery !== undefined) return;
    RESPONSE_PENDING_STATE.handleRejection(flow, code, violation);
  }

  handleCredit(flow: OutgoingFlow, count: number): void {
    if (this.delivery !== undefined) return;
    flow.outbox?.grant(count);
  }

  cancel(flow: OutgoingFlow, code: ErrorCode): void {
    if (this.delivery !== undefined) return;
    flow.cancelWith(ChannelError.reject(code));
  }

  end(flow: OutgoingFlow, error: Error): void {
    flow.failWith(error);
  }

  settle(): void {
    this.delivery?.();
  }
}

class OutcomeState implements OutgoingState {
  startDispatch(): void {}

  finishDispatch(): void {}

  handleResponse(): void {}

  handleRejection(): void {}

  handleCredit(): void {}

  cancel(): void {}

  end(): void {}
}

const PENDING_STATE = new PendingState();
const UNSENT_STATE = new UnsentState();
const RESPONSE_PENDING_STATE = new ResponsePendingState();
const CANCEL_PENDING_STATE = new CancelPendingState();
const OUTCOME_STATE = new OutcomeState();

export class OutgoingFlow implements ResponseSource, StreamSink, EventListenerObject {
  readonly exchangeId: number;
  readonly type: IMessage;
  readonly inbox: Inbox | undefined;
  readonly outbox: Outbox | undefined;
  readonly #host: OutgoingHost;
  readonly #receiveWindow: ReceiveWindow | undefined;
  #state: OutgoingState = PENDING_STATE;
  #sentItemCount = 0;
  #pendingDeliveriesItemCount = 0;
  #resolveResponse: ((value: unknown) => void) | undefined;
  #rejectResponse: ((error: Error) => void) | undefined;
  #signal: AbortSignal | undefined;
  #pendingDeliveries: Fifo<() => void> | undefined;

  constructor(host: OutgoingHost, exchangeId: number, type: IMessage) {
    this.#host = host;
    this.exchangeId = exchangeId;
    this.type = type;
    this.inbox = type.hasResponseStream ? new Inbox() : undefined;
    this.outbox = type.hasMessageStream ? new Outbox(this, MessageSegment.MessageItem) : undefined;
    this.#receiveWindow = type.hasResponseStream
      ? new ReceiveWindow(host.streamWindow, type.responseItemSize)
      : undefined;
  }

  grantInitialCredit(): void {
    if (this.#receiveWindow === undefined) return;

    const count = this.#receiveWindow.getInitialGrant();

    if (!(count > 0)) return;
    this.#host.writeResponseCredit(this.exchangeId, count);
  }

  getSenderHandle(): unknown {
    const response =
      this.inbox === undefined
        ? new Promise((resolve, reject) => ((this.#resolveResponse = resolve), (this.#rejectResponse = reject)))
        : new ResponseStream(this, this.inbox);

    return this.outbox === undefined ? response : { stream: new StreamWriter(this, this.outbox), response };
  }

  attachSignal(signal: AbortSignal): void {
    if (this.#state === OUTCOME_STATE) return;
    this.#signal = signal;
    signal.addEventListener('abort', this, { once: true });
  }

  startDispatch(): void {
    this.#state.startDispatch(this);
  }

  finishDispatch(): void {
    this.#state.finishDispatch(this);
  }

  handleResponse(segment: MessageSegment, body: BinaryReader, session: Session): void {
    this.#state.handleResponse(this, segment, body, session);
  }

  handleRejection(code: ErrorCode, violation?: Violation): void {
    this.#state.handleRejection(this, code, violation);
  }

  receiveItem(value: unknown): void {
    if (!this.#host.deferSettlement(this)) return this.inbox?.push(value);
    this.#deferItem(() => this.inbox?.push(value));
  }

  receiveItemError(error: ChannelError): void {
    if (!this.#host.deferSettlement(this)) return this.cancelWith(error);
    this.#deferItem(() => this.cancelWith(error));
  }

  #deferItem(delivery: () => void): void {
    (this.#pendingDeliveries ??= new Fifo()).push(delivery);
    if (this.#state !== RESPONSE_PENDING_STATE) return;
    this.enter(new DeliveryPendingState());
  }

  receiveFinal(delivery: () => void): void {
    this.#host.discardDeferredCredit(FrameKind.ResponseCredit, this.exchangeId);
    if (!this.#host.deferSettlement(this)) return delivery();
    this.enter(new DeliveryPendingState(delivery));
  }

  settle(): void {
    if (this.#state === OUTCOME_STATE) {
      this.#pendingDeliveries = undefined;

      return;
    }

    const delivery = this.#pendingDeliveries?.shift();

    if (delivery !== undefined) {
      delivery();
      if (this.#state instanceof DeliveryPendingState && !this.#state.isFinal && this.#pendingDeliveries?.size === 0)
        this.enter(RESPONSE_PENDING_STATE);

      return;
    }

    if (!(this.#state instanceof DeliveryPendingState)) return;
    this.#state.settle();
  }

  validateSegment(segment: MessageSegment, body: BinaryReader): void {
    const validates = this.#host.validatesInput;

    Validation.prepareBody(validates, this.type.limit, body);
    if (segment === MessageSegment.ResponseItem) {
      Validation.validateItem(validates, this.type.responseItemRange, ++this.#pendingDeliveriesItemCount);
      this.#receiveWindow?.recordReceipt(body.unreadLength);
    } else if (segment === MessageSegment.ResponseEnd && this.type.hasResponseStream)
      Validation.validateEnd(validates, this.type.responseItemRange, this.#pendingDeliveriesItemCount);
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

  get #awaitsResponse(): boolean {
    return (
      this.#state === RESPONSE_PENDING_STATE || (this.#state instanceof DeliveryPendingState && !this.#state.isFinal)
    );
  }

  ackItem(): void {
    // Buffered items can remain after their exchange completes.
    if (!this.#awaitsResponse) return;

    const count = this.#receiveWindow?.ackItem() ?? 0;

    if (count === 0) return;
    this.#host.writeResponseCredit(this.exchangeId, count);
  }

  writeSegment(segment: MessageSegment, value: unknown): void {
    if (this.#state !== UNSENT_STATE && !this.#awaitsResponse)
      throw ChannelError.createChannelEnd(ErrorCode.ClosedChannel);

    const validates = this.#host.validatesOutput;

    if (segment === MessageSegment.MessageItem)
      Validation.validateItem(validates, this.type.messageItemRange, this.#sentItemCount + 1);
    else Validation.validateEnd(validates, this.type.messageItemRange, this.#sentItemCount);
    try {
      this.#host.writeMessageSegment(this.exchangeId, this.type, segment, value);
    } catch (error) {
      if (error instanceof ChannelError && error.violation !== undefined) throw error;
      this.cancelWith(ChannelError.reject(ErrorCode.Cancellation));
      throw error;
    }

    if (segment !== MessageSegment.MessageItem) return;
    this.#sentItemCount++;
  }

  cancelWith(error: ChannelError): void {
    this.enter(CANCEL_PENDING_STATE);
    this.#host.discardDeferredCredit(FrameKind.ResponseCredit, this.exchangeId);
    this.deliverError(error);
    if (this.writeCancel()) return;
    this.enter(OUTCOME_STATE);
    this.release();
  }

  enter(state: OutgoingState): void {
    this.#state = state;
  }

  completeWith(value: unknown): void {
    this.#state = OUTCOME_STATE;
    this.release();
    this.outbox?.close();
    if (this.inbox === undefined) this.#resolveResponse?.(value);
    else this.inbox.end({ kind: FinalEventKind.Value, value });
  }

  failWith(error: Error): void {
    this.#state = OUTCOME_STATE;
    this.release();
    this.deliverError(error);
  }

  deliverError(error: Error): void {
    this.outbox?.fail(error instanceof ChannelError ? error : ChannelError.reject(ErrorCode.MalformedMessage));
    if (this.inbox === undefined) this.#rejectResponse?.(error);
    else this.inbox.end({ kind: FinalEventKind.Error, error });
  }

  release(): void {
    this.#signal?.removeEventListener('abort', this);
    this.#signal = undefined;
    this.#host.release(this);
  }

  withdraw(): void {
    this.#host.withdraw(this);
  }

  writeCancel(): boolean {
    return this.#host.writeCancel(this.exchangeId);
  }
}
