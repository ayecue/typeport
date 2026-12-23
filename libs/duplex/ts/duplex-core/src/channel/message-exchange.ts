import { type BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { ChunkAssembler, ChunkOutcomeKind } from '@typeport/typecast-stream';
import { ErrorCode, FrameKind, Requirement, Role as DefinitionRole, Violation } from '../definition.generated.js';
import { ChannelError } from '../errors.js';
import type { Control } from '../frame/control.js';
import type { FrameEncoder } from '../frame/encoder.js';
import { FrameReader, type Frame, type FrameHead } from '../frame/reader.js';
import type { Route } from '../frame/route.js';
import type { InboundSlice } from '../transport/endpoints.js';
import type { Transport } from '../transport/index.js';
import type { Work } from '../transport/work-queue.js';
import type { Session } from '../migration/session.js';
import { CORE, type Inbound, type PeerOf, type Protocol, type Role } from '../protocol/index.js';
import { MessageSegment, type AnyMessage, type IMessage } from '../protocol/message.js';
import type { QueueItem } from './connection/context.js';
import type { Connection } from './connection/index.js';
import {
  CancelFrame,
  CreditFrame,
  DeferredFrames,
  RejectionFrame,
  type CreditKind,
  type DeferrableFrame
} from './deferred-frames.js';
import { IncomingFlow, type IncomingHost } from './flows/inbound.js';
import { OutgoingFlow, type OutgoingHost } from './flows/outbound.js';
import { IncomingFlowTable, OutgoingFlowTable } from './flows/tables.js';
import { Validation } from './flows/validation.js';
import type { Bundle, ChannelSettings } from './options.js';
import { RouteContext } from './router.js';
import type { RouterChain } from './routes.js';
import { NO_LIMIT } from '../const.js';

export interface SendOptions {
  readonly signal?: AbortSignal;
  readonly bundle?: Bundle;
}

const NOTIFICATION_CONTEXT = new RouteContext();

interface NotificationHost {
  handleNotification(session: Session, remoteType: IMessage, body: BinaryReader): void;
}

class NotificationWork implements Work {
  constructor(
    private readonly host: NotificationHost,
    private readonly session: Session,
    private readonly remoteType: IMessage,
    private readonly body: BinaryReader
  ) {}

  proceed(): void {
    this.host.handleNotification(this.session, this.remoteType, this.body);
  }
}

class SettlementWork implements Work {
  constructor(private readonly flow: OutgoingFlow) {}

  proceed(): void {
    this.flow.settle();
  }
}

export class MessageExchange<P extends Protocol, L extends PeerOf<P>> implements OutgoingHost, IncomingHost {
  readonly streamWindow: number;
  readonly #protocol: P;
  readonly #role: Role;
  readonly #transport: Transport;
  readonly #settings: ChannelSettings;
  readonly #connection: Connection;
  readonly #routerChain: RouterChain<P, L>;
  readonly #outgoingFlows = new OutgoingFlowTable();
  readonly #incomingFlows = new IncomingFlowTable();
  #cachedRoute: Route | undefined;
  readonly #fragments = new ChunkAssembler();
  #handshakeFragments: ChunkAssembler | undefined;
  readonly #deferredFrames: DeferredFrames;
  #nextDeadline: number | undefined;
  #cancelDeadlineTimer: (() => void) | undefined;
  #cancelWriteRetry: (() => void) | undefined;

  constructor(
    protocol: P,
    role: Role,
    transport: Transport,
    settings: ChannelSettings,
    connection: Connection,
    routes: RouterChain<P, L>
  ) {
    this.#protocol = protocol;
    this.#role = role;
    this.#transport = transport;
    this.#settings = settings;
    this.#connection = connection;
    this.#routerChain = routes;
    this.streamWindow = settings.streamWindow;
    this.#deferredFrames = new DeferredFrames(settings.limits.readyItems);
  }

  get validatesInput(): boolean {
    return this.#role === DefinitionRole.Provider;
  }

  get validatesOutput(): boolean {
    return this.#settings.validates;
  }

  send(message: AnyMessage, options: SendOptions): unknown {
    const type = message.constructor as IMessage;
    const bundle = options.bundle ?? this.#settings.bundle;

    if (!type.hasResponse) {
      this.#sendMessage(message, type, undefined, bundle);

      return undefined;
    }

    const flow = this.#openOutgoingFlow(type);
    const handle = flow.getSenderHandle();
    const { signal } = options;

    try {
      if (signal?.aborted === true) throw ChannelError.reject(ErrorCode.Cancellation);
      if (this.#outgoingFlows.size > this.#settings.limits.pendingItems) throw ChannelError.reject(ErrorCode.Overload);
      this.#sendMessage(message, type, flow, bundle);
    } catch (error) {
      flow.end(error as Error);

      return handle;
    }

    if (signal !== undefined) flow.attachSignal(signal);

    return handle;
  }

  receive({ batch, slice, connection, core }: InboundSlice): boolean {
    return this.#readFrames(batch, slice.start, slice.end, connection, core);
  }

  #readFrames(batch: Uint8Array, start: number, end: number, connection: number | undefined, core: number): boolean {
    const frameReader = new FrameReader(batch, start, end);
    const isCurrentCore = core === CORE.major;
    const maxMessage = this.#settings.maxMessage;

    // The assembler copies fragments immediately. Other frames can leave a
    // reader in the work queue or expose the batch to a custom payload codec.
    let fragmentsOnly = true;

    try {
      for (;;) {
        const session = this.#connection.session;

        frameReader.coreMinor = session?.core.minor ?? BinaryWriter.NEWEST_MINOR;
        frameReader.protocolMinor = session?.minor ?? BinaryWriter.NEWEST_MINOR;

        const frame = frameReader.readNext();

        if (frame === undefined) return fragmentsOnly;
        if (frame.kind === FrameKind.Fragment) {
          this.#handleFragment(connection, core, frame.bytes, frame.isLastPiece);
          frameReader.skipFrame();
          continue;
        }

        fragmentsOnly = false;
        if (isCurrentCore && frameReader.lastFrameLength > maxMessage && !FrameReader.isControl(frame.kind)) {
          this.#refuseOverLimit(connection, frame.kind, 'id' in frame ? frame.id : undefined);
        } else if (isCurrentCore || FrameReader.isStable(frame)) {
          this.#handleFrame(connection, frame);
        }

        frameReader.skipFrame();
      }
    } catch {
      return false;
    }
  }

  /** Returns false if items remain because the bytes awaiting transmission reached their limit. */
  sendQueue(): boolean {
    const connection = this.#connection;
    const route = connection.getActiveRoute();

    if (route === undefined) return false;

    while (connection.queuedCount > 0) {
      if (!this.#flushDeferredFrames() || !this.#transport.hasCapacity) {
        this.#scheduleWriteRetry();

        return false;
      }

      this.#sendQueueItem(route.connection, route.session, connection.dequeue()!);
    }

    return true;
  }

  #writeOrDefer(connection: number, frame: DeferrableFrame): void {
    const session = this.#findSession(connection);

    if (session === undefined) return;

    if (this.#flushDeferredFrames() && this.#transport.hasCapacity) {
      this.#writeDeferrableFrame(connection, session, frame);

      return;
    }

    frame.defer(this.#deferredFrames);
    this.#scheduleWriteRetry();
  }

  #writeDeferrableFrame(connection: number, session: Session, frame: DeferrableFrame): void {
    const transport = this.#transport;
    const { bundle, maxMessage } = this.#settings;

    frame.write(transport.begin(this.#routeOf(connection), bundle, session.minor, maxMessage));
    try {
      transport.commit(frame.isStream);
    } catch (error) {
      // A rejection over the message limit is dropped, and must not stop the remaining frames.
      if (!(error instanceof ChannelError)) throw error;
    }
  }

  /** Returns false if frames remain because the bytes awaiting transmission reached their limit. */
  #flushDeferredFrames(): boolean {
    const deferredFrames = this.#deferredFrames;

    if (deferredFrames.size === 0) return true;

    const route = this.#connection.getActiveRoute();

    if (route === undefined) return true;

    while (deferredFrames.size > 0) {
      if (!this.#transport.hasCapacity) {
        this.#scheduleWriteRetry();

        return false;
      }

      this.#writeDeferrableFrame(route.connection, route.session, deferredFrames.shift()!);
    }

    return true;
  }

  #scheduleWriteRetry(): void {
    this.#cancelWriteRetry ??= this.#transport.scheduleCapacityRetry(() => {
      this.#cancelWriteRetry = undefined;
      if (!this.#flushDeferredFrames()) return;
      this.sendQueue();
    });
  }

  #sendQueueItem(connection: number, session: Session, { type, body, bundle, flow }: QueueItem): void {
    flow?.startDispatch();
    try {
      const frames = this.#beginFrame(connection, bundle, session.minor);

      try {
        session.writePendingBody(frames, type, body, flow?.exchangeId, this.#protocol.version.minor);
      } finally {
        this.#transport.commit();
      }
    } catch (error) {
      flow?.end(error instanceof ChannelError ? error : ChannelError.reject(ErrorCode.MalformedMessage));

      return;
    }

    flow?.finishDispatch();
  }

  end(connection: number | undefined, reason: ErrorCode): void {
    if (connection !== undefined) this.#transport.release(this.#routeOf(connection));
    this.#connection.clearQueue();
    this.#deferredFrames.clear();
    this.#cancelWriteRetry?.();
    this.#cancelWriteRetry = undefined;
    this.#fragments.clear();
    this.#handshakeFragments = undefined;
    this.#transport.removeFragmentMark(this);
    this.#cancelDeadlineTimer?.();
    this.#cancelDeadlineTimer = undefined;
    this.#nextDeadline = undefined;

    const error = ChannelError.createChannelEnd(reason);

    for (const flow of this.#outgoingFlows.toArray()) flow.end(error);
    for (const flow of this.#incomingFlows.drain()) flow.end(reason);
  }

  /** Drops the frame if the queued bytes exceed their limit. */
  writeControl(control: Control, connection: number | undefined): void {
    const transport = this.#transport;

    if (!transport.hasCapacity) return;

    const minor = this.#connection.session?.core.minor ?? BinaryWriter.NEWEST_MINOR;
    const frames = transport.begin(this.#routeOf(connection), this.#settings.bundle, minor, NO_LIMIT);

    try {
      frames.writeControl(control);
    } finally {
      transport.commit();
    }
  }

  getTime(): number {
    return this.#transport.driver.getTime();
  }

  scheduleDeadline(at: number): void {
    if (this.#nextDeadline !== undefined && this.#nextDeadline <= at) return;
    this.#cancelDeadlineTimer?.();

    const driver = this.#transport.driver;

    this.#nextDeadline = at;
    this.#cancelDeadlineTimer = driver.scheduleTimeout(Math.max(at - driver.getTime(), 0), () =>
      this.#handleDeadline()
    );
  }

  route(typeId: number, message: AnyMessage, context: RouteContext): unknown {
    return this.#routerChain.route(typeId, message as Inbound<P, L>, context);
  }

  writeMessageSegment(exchangeId: number, type: IMessage, segment: MessageSegment, value: unknown): void {
    const route = this.#connection.getActiveRoute();

    if (route === undefined) throw ChannelError.createChannelEnd(ErrorCode.ClosedChannel);
    this.#writeSegment(route.connection, route.session, exchangeId, type, segment, value);
  }

  writeResponseSegment(
    connection: number,
    exchangeId: number,
    type: IMessage,
    segment: MessageSegment,
    value: unknown
  ): void {
    const session = this.#findSession(connection);

    if (session === undefined) return;
    this.#writeSegment(connection, session, exchangeId, type, segment, value);
  }

  writeRejection(connection: number, exchangeId: number, code: ErrorCode, violation?: Violation): void {
    this.#writeOrDefer(connection, new RejectionFrame(exchangeId, code, violation));
  }

  writeResponseCredit(exchangeId: number, count: number): void {
    const connection = this.#connection.activeId;

    if (connection === undefined) return;
    this.#writeOrDefer(connection, new CreditFrame(FrameKind.ResponseCredit, exchangeId, count));
  }

  writeMessageCredit(connection: number, exchangeId: number, count: number): void {
    this.#writeOrDefer(connection, new CreditFrame(FrameKind.MessageCredit, exchangeId, count));
  }

  discardDeferredCredit(kind: CreditKind, exchangeId: number): void {
    this.#deferredFrames.discardCredit(kind, exchangeId);
  }

  writeCancel(exchangeId: number): boolean {
    const route = this.#connection.reason === undefined ? this.#connection.getActiveRoute() : undefined;

    if (route === undefined) return false;

    this.#writeOrDefer(route.connection, new CancelFrame(exchangeId));

    return true;
  }

  withdraw(flow: OutgoingFlow): boolean {
    return this.#connection.withdraw(flow);
  }

  release(flow: OutgoingFlow): void {
    this.#outgoingFlows.remove(flow);
  }

  deferSettlement(flow: OutgoingFlow): boolean {
    if (!this.#transport.hasQueuedWork) return false;
    this.#transport.enqueue(new SettlementWork(flow));

    return true;
  }

  canHandle(): boolean {
    return this.#incomingFlows.busyCount < this.#settings.limits.activeResponses;
  }

  handleBusy(flow: IncomingFlow): void {
    this.#incomingFlows.handleBusy(flow);
  }

  handleFinish(flow: IncomingFlow): void {
    this.#incomingFlows.remove(flow);
  }

  #openOutgoingFlow(type: IMessage): OutgoingFlow {
    const flow = new OutgoingFlow(this, this.#outgoingFlows.nextId, type);

    this.#outgoingFlows.add(flow);

    return flow;
  }

  #sendMessage(message: AnyMessage, type: IMessage, flow: OutgoingFlow | undefined, bundle: Bundle): void {
    const connection = this.#connection;
    const route = connection.getActiveRoute();

    if (route === undefined) {
      if (connection.queuedCount >= this.#settings.limits.queuedItems) throw ChannelError.reject(ErrorCode.Overload);

      const writer = new BinaryWriter();

      writer.validate(this.#settings.validates);
      this.#settings.codec.encodeMessage(message, writer);
      if (writer.size > this.#getBodyLimit(type))
        throw ChannelError.createInvalid(new Violation({ path: [], requirement: Requirement.Limit }));
      connection.queue({ type, body: writer.copyBytes(), bundle, flow });

      return;
    }

    if (connection.queuedCount > 0 && !this.sendQueue()) throw ChannelError.reject(ErrorCode.Overload);

    const { session } = route;
    const validates = this.#settings.validates;
    const limit = this.#getBodyLimit(type);

    if (flow === undefined) {
      const frames = this.#beginFrame(route.connection, bundle, session.minor, validates, limit);

      try {
        session.writeMessage(frames, message, undefined);
      } finally {
        this.#transport.commit();
      }

      return;
    }

    flow.startDispatch();

    const frames = this.#beginFrame(route.connection, bundle, session.minor, validates, limit);

    try {
      session.writeMessage(frames, message, flow.exchangeId);
    } finally {
      this.#transport.commit();
    }

    flow.finishDispatch();
  }

  #beginFrame(connection: number, bundle: Bundle, minor: number, validates = false, limit = NO_LIMIT): FrameEncoder {
    if (!this.#flushDeferredFrames()) throw ChannelError.reject(ErrorCode.Overload);

    const frames = this.#transport.begin(this.#routeOf(connection), bundle, minor, this.#settings.maxMessage);

    frames.validate(validates, limit);

    return frames;
  }

  #handleFrame(connection: number | undefined, frame: Frame): void {
    switch (frame.kind) {
      case FrameKind.Listen:
      case FrameKind.Open:
      case FrameKind.Ack:
      case FrameKind.Refuse:
      case FrameKind.Ping:
      case FrameKind.Pong:
      case FrameKind.Close:
        return this.#connection.handleControl(frame, connection);
      default:
        break;
    }

    const session = this.#connection.session;

    if (connection === undefined || connection !== this.#connection.activeId || session === undefined) return;
    this.#connection.recordActivity();
    switch (frame.kind) {
      case FrameKind.Message:
        if (frame.id === undefined) this.#receiveNotification(session, frame.typeId, frame.body);
        else this.#receiveRequest(connection, session, frame.typeId, frame.id, frame.body);

        return;
      case FrameKind.ResponseStart:
        return this.#outgoingFlows.get(frame.id)?.handleResponse(MessageSegment.ResponseStart, frame.body, session);
      case FrameKind.ResponseItem:
        return this.#outgoingFlows.get(frame.id)?.handleResponse(MessageSegment.ResponseItem, frame.body, session);
      case FrameKind.ResponseEnd:
        return this.#outgoingFlows.get(frame.id)?.handleResponse(MessageSegment.ResponseEnd, frame.body, session);
      case FrameKind.Failure:
        if (frame.code !== undefined)
          return this.#outgoingFlows.get(frame.id)?.handleRejection(frame.code, frame.violation);

        return this.#outgoingFlows.get(frame.id)?.handleResponse(MessageSegment.Failure, frame.body, session);
      case FrameKind.MessageItem:
        return this.#incomingFlows.get(frame.id)?.handleSegment(MessageSegment.MessageItem, frame.body, session);
      case FrameKind.MessageEnd:
        return this.#incomingFlows.get(frame.id)?.handleSegment(MessageSegment.MessageEnd, frame.body, session);
      case FrameKind.ResponseCredit:
        return this.#incomingFlows.get(frame.id)?.handleCredit(frame.count);
      case FrameKind.MessageCredit:
        return this.#outgoingFlows.get(frame.id)?.handleCredit(frame.count);
      case FrameKind.Cancel:
        return this.#incomingFlows.get(frame.id)?.cancel();
    }
  }

  #receiveNotification(session: Session, typeId: number, body: BinaryReader): void {
    let remoteType: IMessage;

    try {
      remoteType = session.getRemoteType(this.#protocol.messages, this.#role, typeId);
    } catch {
      return;
    }

    this.#transport.enqueue(new NotificationWork(this, session, remoteType, body.getRemainderReader()));
  }

  handleNotification(session: Session, remoteType: IMessage, body: BinaryReader): void {
    if (session !== this.#connection.session) return;

    let message: AnyMessage;

    try {
      Validation.prepareBody(this.validatesInput, remoteType.limit, body);
      message = session.readMessage(remoteType, body);
    } catch {
      return;
    }

    const type = message.constructor as IMessage;

    if (type.hasResponse) return;
    this.#routerChain.notify(type.id, message as Inbound<P, L>, NOTIFICATION_CONTEXT);
  }

  #receiveRequest(connection: number, session: Session, typeId: number, exchangeId: number, body: BinaryReader): void {
    const incomingFlows = this.#incomingFlows;

    if (incomingFlows.get(exchangeId) !== undefined) return;
    if (incomingFlows.readyCount >= this.#settings.limits.readyItems)
      return this.writeRejection(connection, exchangeId, ErrorCode.Overload);

    let remoteType: IMessage;
    let type: IMessage;

    try {
      remoteType = session.getRemoteType(this.#protocol.messages, this.#role, typeId);
      type = session.getLocalType(remoteType);
    } catch (error) {
      if (!(error instanceof ChannelError))
        return this.writeRejection(connection, exchangeId, ErrorCode.MalformedMessage);

      return this.writeRejection(connection, exchangeId, error.code ?? ErrorCode.MalformedMessage, error.violation);
    }

    if (!type.hasResponse) return this.writeRejection(connection, exchangeId, ErrorCode.UnhandledMessage);

    const flow = new IncomingFlow(
      this,
      connection,
      exchangeId,
      type,
      remoteType,
      type.timeout ?? this.#settings.timeout,
      body.getRemainderReader()
    );

    incomingFlows.add(flow);
    this.#transport.enqueue(flow);
  }

  findSession(connection: number): Session | undefined {
    return this.#findSession(connection);
  }

  #writeSegment(
    connection: number,
    session: Session,
    exchangeId: number,
    type: IMessage,
    segment: MessageSegment,
    value: unknown
  ): void {
    const validates = this.#settings.validates;
    const limit = this.#getBodyLimit(type);
    const frames = this.#beginFrame(connection, this.#settings.bundle, session.minor, validates, limit);

    try {
      session.writeSegment(frames, segment, exchangeId, type, value);
    } finally {
      this.#transport.commit(type.hasMessageStream || type.hasResponseStream);
    }
  }

  #getBodyLimit(type: IMessage): number {
    return this.#settings.validates && this.#role === DefinitionRole.Client ? type.limit : NO_LIMIT;
  }

  #handleDeadline(): void {
    this.#cancelDeadlineTimer = undefined;
    this.#nextDeadline = undefined;

    const now = this.#transport.driver.getTime();
    let next: number | undefined;

    for (const flow of this.#incomingFlows.toArray()) {
      if (flow.deadline !== undefined && flow.deadline <= now) flow.handleDeadline(now);
      if (!(
        this.#incomingFlows.get(flow.exchangeId) === flow &&
        flow.deadline !== undefined &&
        (next === undefined || flow.deadline < next)
      ))
        continue;
      next = flow.deadline;
    }

    if (next === undefined) return;
    this.scheduleDeadline(next);
  }

  #handleFragment(connection: number | undefined, core: number, bytes: Uint8Array, isLastPiece: boolean): void {
    if (connection === undefined) {
      const fragments = (this.#handshakeFragments ??= new ChunkAssembler());
      const outcome = fragments.add(bytes, isLastPiece, (first) => {
        const head = FrameReader.readHead(first);

        return head !== undefined && FrameReader.isControl(head.kind) ? head.length : undefined;
      });

      if (outcome.kind === ChunkOutcomeKind.Complete)
        this.#readFrames(outcome.bytes, 0, outcome.bytes.length, connection, core);

      return;
    }

    if (core !== CORE.major || connection !== this.#connection.activeId) return;

    let isNotification = false;
    let refusedHead: FrameHead | undefined;
    const outcome = this.#fragments.add(bytes, isLastPiece, (first) => {
      const head = FrameReader.readHead(first);

      if (head !== undefined && (head.length <= this.#settings.maxMessage || FrameReader.isControl(head.kind))) {
        isNotification = head.kind === FrameKind.Message && head.id === undefined;

        return head.length;
      }

      refusedHead = head;

      return undefined;
    });

    switch (outcome.kind) {
      case ChunkOutcomeKind.Incomplete:
        if (isNotification) this.#transport.addFragmentMark(this);

        return;
      case ChunkOutcomeKind.Refusal:
        this.#transport.removeFragmentMark(this);
        if (refusedHead !== undefined) this.#refuseOverLimit(connection, refusedHead.kind, refusedHead.id);

        return;
      case ChunkOutcomeKind.Complete:
        this.#transport.fillFragmentMark(this);
        this.#readFrames(outcome.bytes, 0, outcome.bytes.length, connection, core);
        this.#transport.removeFragmentMark(this);
    }
  }

  #refuseOverLimit(connection: number | undefined, kind: FrameKind, id: number | undefined): void {
    if (connection === undefined || connection !== this.#connection.activeId || id === undefined) return;
    switch (kind) {
      case FrameKind.Message:
        if (this.#incomingFlows.get(id) !== undefined) return;

        return this.writeRejection(connection, id, ErrorCode.Overload);
      case FrameKind.MessageItem:
      case FrameKind.MessageEnd:
        return this.#incomingFlows.get(id)?.rejectAndCancel(ErrorCode.Overload);
      case FrameKind.ResponseStart:
      case FrameKind.ResponseItem:
        return this.#outgoingFlows.get(id)?.cancel(ErrorCode.Overload);
      case FrameKind.ResponseEnd:
      case FrameKind.Failure:
        return this.#outgoingFlows.get(id)?.handleRejection(ErrorCode.Overload);
      default:
        return;
    }
  }

  #findSession(connection: number): Session | undefined {
    return this.#connection.activeId === connection ? this.#connection.session : undefined;
  }

  #routeOf(connection: number | undefined): Route {
    const route = this.#cachedRoute;

    if (route !== undefined && route.connection === connection) return route;

    return (this.#cachedRoute = { from: this.#role, channel: this.#protocol.channelId, connection });
  }
}
