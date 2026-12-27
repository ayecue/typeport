import { PendingEncoding, type SendDescription, type SendPolicy } from '@typeport/duplex-strategy';

import { ErrorCode, type AnyMessage, type IMessage } from '@typeport/duplex-core';
import { ChannelError } from '@typeport/duplex-transport';
import type { WritePermit, EndpointOutput } from '@typeport/duplex-transport/endpoint';
import type { ChannelObserver } from '../monitoring/channel.js';
import type { Session } from '../session/identity.js';

import type { Connection } from '../connection/lifecycle.js';
import type { OutgoingHost } from '../flows/outbound/host.js';
import { OutgoingFlow } from '../flows/outbound/flow.js';
import type { OutgoingFlowTable } from '../flows/outbound/table.js';
import type { SendOptions } from '../endpoint/options.js';
import type { ChannelSettings } from '../configuration/settings.js';
import type { ChannelOutput } from './frames.js';
import type { MessageQueue, QueueItem } from './queue.js';

type SendAccess = Pick<EndpointOutput, 'hasWaitingWriters' | 'requestPromptFlush'>;

export class MessageSender {
  readonly #policy: SendPolicy<IMessage>;
  readonly #settings: ChannelSettings;
  readonly #capacity: SendAccess;
  readonly #connection: Connection;
  readonly #messageQueue: MessageQueue;
  readonly #output: ChannelOutput;
  readonly #flows: OutgoingFlowTable;
  readonly #host: OutgoingHost;
  readonly #metrics: ChannelObserver | undefined;
  #admissionGeneration: symbol | undefined;

  constructor(
    policy: SendPolicy<IMessage>,
    settings: ChannelSettings,
    capacity: SendAccess,
    connection: Connection,
    messageQueue: MessageQueue,
    output: ChannelOutput,
    flows: OutgoingFlowTable,
    host: OutgoingHost,
    metrics?: ChannelObserver
  ) {
    this.#policy = policy;
    this.#settings = settings;
    this.#capacity = capacity;
    this.#connection = connection;
    this.#messageQueue = messageQueue;
    this.#output = output;
    this.#flows = flows;
    this.#host = host;
    this.#metrics = metrics;
  }

  send(message: AnyMessage, options: SendOptions, prompt = false): unknown {
    const generation = this.#messageQueue.generation;
    const session = this.#connection.session;
    const type = Object.getPrototypeOf(message)?.constructor as IMessage | undefined;

    if (!type || !this.#policy.catalog.declares(type) || Object.getPrototypeOf(message) !== type.prototype)
      throw ChannelError.createUnavailable();

    const flow = type.hasResponse ? this.#openFlow(type) : undefined;
    const handle = flow?.getSenderHandle();

    try {
      const description = this.#describe(generation, type, flow, options, prompt);

      if (generation !== this.#messageQueue.generation) throw this.#connection.createSessionEnd(session);
      if (session) this.#output.requireSession(session);
      if (!flow?.hasOutcome) this.#sendMessage(message, type, flow, description);
    } catch (error) {
      if (ChannelError.isOverloadRejection(error)) this.#metrics?.recordOverloadReturn();
      if (!flow) throw error;
      flow.end(error as Error);
    }

    return handle;
  }

  #describe(
    generation: symbol,
    type: IMessage,
    flow: OutgoingFlow | undefined,
    options: SendOptions,
    prompt: boolean
  ): SendDescription {
    if (generation === this.#admissionGeneration) throw ChannelError.reject(ErrorCode.Overload);

    const previous = this.#admissionGeneration;

    this.#admissionGeneration = generation;
    try {
      const signal = flow && options.signal;

      if (signal?.aborted) throw ChannelError.reject(ErrorCode.Cancellation);
      if (flow && this.#flows.size > this.#settings.limits.pendingItems) throw ChannelError.reject(ErrorCode.Overload);

      const description = this.#policy.describe(type, options.bundle, prompt);

      if (description.messageId !== type.id) throw ChannelError.createUnavailable();
      if (signal && flow) {
        if (signal.aborted) throw ChannelError.reject(ErrorCode.Cancellation);
        flow.attachSignal(signal);
      }

      return description;
    } finally {
      this.#admissionGeneration = previous;
    }
  }

  /** Returns false if messages remain until the transport has capacity, or if the session ended. */
  flushQueue(): boolean {
    const route = this.#connection.getActiveRoute();

    if (route === undefined) return false;

    const { session } = route;
    const messageQueue = this.#messageQueue;
    const output = this.#output;

    while (messageQueue.size > 0) {
      const item = messageQueue.first;

      if (!item) return false;

      const permit = output.tryBeginPending(session, item.bundle);

      // The capacity callback can retire this generation or withdraw its head.
      if (!output.canWriteSession(session) || messageQueue.first !== item) {
        permit?.discard();
        if (!output.canWriteSession(session)) return false;
        continue;
      }

      if (!permit) {
        output.requestCapacity();

        return false;
      }

      messageQueue.dequeue();
      this.#sendPendingItem(permit, session, item);
      if (!output.canWriteSession(session)) return false;
    }

    return output.canWriteSession(session);
  }

  #openFlow(type: IMessage): OutgoingFlow {
    const flow = new OutgoingFlow(this.#host, this.#flows.nextId, type);

    this.#flows.add(flow);

    return flow;
  }

  #sendMessage(
    message: AnyMessage,
    type: IMessage,
    flow: OutgoingFlow | undefined,
    description: SendDescription
  ): void {
    const closeReason = this.#output.peerCloseReason;

    if (closeReason !== undefined) throw ChannelError.createChannelEnd(closeReason);

    const route = this.#connection.getActiveRoute();

    if (route === undefined) {
      const generation = this.#messageQueue.generation;

      try {
        this.#messageQueue.enqueue(message, type, flow, description.bundle, description.prompt, description.bodyLimit);
        if (generation !== this.#messageQueue.generation && !flow?.hasOutcome)
          throw this.#connection.createSessionEnd();
      } finally {
        if (generation === this.#messageQueue.generation) this.flushQueue();
      }

      return;
    }

    const { session } = route;

    this.#writeMessage(session, message, type, flow, description);
    flow?.finishDispatch();
    if (!description.prompt || !this.#output.canWriteSession(session)) return;
    this.#capacity.requestPromptFlush();
  }

  #writeMessage(
    session: Session,
    message: AnyMessage,
    type: IMessage,
    flow: OutgoingFlow | undefined,
    description: SendDescription
  ): void {
    const settings = this.#settings;
    const output = this.#output;
    const previous = this.#admissionGeneration;
    let permit: WritePermit;

    this.#admissionGeneration = this.#messageQueue.generation;
    try {
      if ((this.#messageQueue.size > 0 && !this.flushQueue()) || !output.flushDeferredFrames()) {
        output.requireSession(session);
        throw ChannelError.reject(ErrorCode.Overload);
      }

      output.requireSession(session);

      const hasWaiters = this.#capacity.hasWaitingWriters();

      output.requireSession(session);
      if (hasWaiters) throw ChannelError.reject(ErrorCode.Overload);

      const limit = Math.min(settings.getBodyLimit(type), description.bodyLimit);

      permit = output.beginFrame(session, description.bundle, settings.validates, limit);
    } finally {
      this.#admissionGeneration = previous;
    }

    try {
      output.requireSession(session);
      if (flow?.hasOutcome) return;
      session.writeMessage(permit.encoder, message, flow?.exchangeId, type, () => output.requireSession(session));
      if (flow?.hasOutcome) return;
      flow?.startDispatch();
      output.commitFrame(permit, session, false, flow);
    } finally {
      permit.discard();
    }
  }

  #sendPendingItem(permit: WritePermit, session: Session, item: QueueItem): void {
    const { flow } = item;

    try {
      this.#writePendingItem(permit, session, item);
    } catch (error) {
      flow?.end(error instanceof ChannelError ? error : ChannelError.reject(ErrorCode.MalformedMessage));

      return;
    } finally {
      permit.discard();
    }

    flow?.finishDispatch();
    if (!item.prompt || !this.#output.canWriteSession(session)) return;
    this.#capacity.requestPromptFlush();
  }

  #writePendingItem(permit: WritePermit, session: Session, { type, body, flow }: QueueItem): void {
    const output = this.#output;
    const encoding = this.#policy.selectPendingEncoding(type, session.sendSession);

    if (encoding === PendingEncoding.Unavailable) throw ChannelError.createUnavailable();

    const { encoder } = permit;

    encoder.validate(false, this.#settings.getBodyLimit(type));
    output.requireSession(session);
    session.writePendingBody(encoder, type, body, flow?.exchangeId, encoding, () => output.requireSession(session));
    if (flow?.hasOutcome) return;

    flow?.startDispatch();
    output.commitFrame(permit, session, false, flow);
  }
}
