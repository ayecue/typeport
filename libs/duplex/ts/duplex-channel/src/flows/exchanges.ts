import type { SendPolicy } from '@typeport/duplex-strategy';
import type { ErrorCode, Role, PeerOf, Protocol, IMessage } from '@typeport/duplex-core';
import { ChannelError, type HandshakeState } from '@typeport/duplex-transport';
import type { EndpointRegistration } from '@typeport/duplex-transport/endpoint';
import type { ChannelSettings } from '../configuration/settings.js';
import type { Connection } from '../connection/lifecycle.js';
import type { ChannelObserver, ChannelGauges } from '../monitoring/channel.js';
import { InputBudget } from '../dispatch/budget.js';
import { DeadlineTimer } from '../dispatch/deadlines.js';
import { NotificationReceiver } from '../dispatch/notifications.js';
import { RequestReceiver } from '../dispatch/requests.js';
import { SettlementWork } from '../dispatch/work/settlement.js';
import { IncomingFlowTable } from './inbound/table.js';
import { OutgoingFlowTable } from './outbound/table.js';
import { RemoteClose } from '../input/close.js';
import { FrameDispatcher } from '../input/dispatcher.js';
import { FragmentReceiver } from '../input/fragments.js';
import { FrameLimits } from '../input/limits.js';
import { SliceReceiver } from '../input/receiver.js';
import { ChannelCapacity } from '../output/capacity.js';
import { ChannelOutput } from '../output/frames.js';
import type { MessageQueue } from '../output/queue.js';
import { MessageSender } from '../output/sender.js';
import type { RouterChain } from '../router/chain.js';

interface ExchangeSetup<P extends Protocol, L extends PeerOf<P>> {
  readonly scheduler: EndpointRegistration['scheduler'];
  readonly writer: EndpointRegistration['writer'];
  readonly dispatch: EndpointRegistration['dispatch'];
  readonly transportMetrics: EndpointRegistration['metrics'];
  readonly settings: ChannelSettings;
  readonly limits: ChannelSettings['limits'];
  readonly messages: Protocol['messages'];
  readonly role: Role;
  readonly policy: SendPolicy<IMessage>;
  readonly routerChain: RouterChain<P, L>;
  readonly connection: Connection;
  readonly messageQueue: MessageQueue;
  readonly metrics: ChannelObserver | undefined;
}

export class ExchangePipeline<P extends Protocol, L extends PeerOf<P>> {
  readonly sender: MessageSender;
  readonly output: ChannelOutput;
  readonly capacity: ChannelCapacity;
  readonly input: SliceReceiver;
  readonly #messageQueue: MessageQueue;
  readonly #incomingFlows: IncomingFlowTable;
  readonly #outgoingFlows = new OutgoingFlowTable();
  readonly #deadlines: DeadlineTimer;
  readonly #fragments: FragmentReceiver;
  readonly #remoteClose: RemoteClose;

  constructor({
    scheduler,
    writer,
    dispatch,
    transportMetrics,
    settings,
    limits,
    messages,
    role,
    policy,
    routerChain,
    connection,
    messageQueue,
    metrics
  }: ExchangeSetup<P, L>) {
    const incomingFlows = new IncomingFlowTable(limits.activeResponses);
    const outgoingFlows = this.#outgoingFlows;
    const inputBudget = new InputBudget(limits.readyItems);
    const deadlines = new DeadlineTimer(scheduler, incomingFlows);
    const remoteClose = new RemoteClose(connection, () => this.#fragments.clearData(), incomingFlows, dispatch);
    const output = new ChannelOutput(settings, writer, connection, remoteClose);
    const frameLimits = new FrameLimits(settings.maxMessage, connection, incomingFlows, outgoingFlows, output);
    const fragments = new FragmentReceiver(dispatch, connection, frameLimits);
    const outgoingHost = {
      settings,
      messages: output,
      messageQueue,
      activity: outgoingFlows,
      dispatch: { deferSettlement: SettlementWork.tryEnqueue.bind(SettlementWork, dispatch) },
      metrics
    };

    const sender = new MessageSender(
      policy,
      settings,
      writer,
      connection,
      messageQueue,
      output,
      outgoingFlows,
      outgoingHost,
      metrics
    );
    const capacity = new ChannelCapacity(writer, connection, messageQueue, output, sender, incomingFlows);
    const incomingHost = {
      settings,
      sessions: connection,
      deadlines,
      router: routerChain,
      inputBudget,
      activity: incomingFlows,
      dispatch,
      responses: output,
      capacity,
      metrics
    };

    const requests = new RequestReceiver(
      messages,
      role,
      settings.timeout,
      inputBudget,
      dispatch,
      incomingFlows,
      incomingHost
    );
    const notifications = new NotificationReceiver(
      messages,
      role,
      settings,
      connection,
      inputBudget,
      dispatch,
      routerChain,
      metrics
    );
    const dispatcher = new FrameDispatcher(
      connection,
      remoteClose,
      notifications,
      requests,
      incomingFlows,
      outgoingFlows
    );

    this.sender = sender;
    this.#messageQueue = messageQueue;
    this.#incomingFlows = incomingFlows;
    this.#deadlines = deadlines;
    this.output = output;
    this.capacity = capacity;
    this.#fragments = fragments;
    this.#remoteClose = remoteClose;
    this.input = new SliceReceiver(connection, frameLimits, fragments, remoteClose, dispatcher, transportMetrics);
  }

  get hasPendingPeerClose(): boolean {
    return this.#remoteClose.isPending;
  }

  get hasPendingBuilder(): boolean {
    return this.#incomingFlows.hasPendingBuilder;
  }

  resumeBuilder(): boolean {
    return this.#incomingFlows.resumeBuilder();
  }

  readGauges(handshakeState: HandshakeState, includeExchangeScan: boolean): ChannelGauges {
    return {
      handshakeState,
      preconnectionMessages: this.#messageQueue.size,
      outboundRequests: this.#outgoingFlows.size,
      inboundRequests: this.#incomingFlows.size,
      awaitingCredit: includeExchangeScan
        ? this.#outgoingFlows.countAwaitingCredit() + this.#incomingFlows.countAwaitingCredit()
        : undefined
    };
  }

  endSession(
    connection: number | undefined,
    reason: ErrorCode,
    clearSession: () => void,
    runTeardown: (step: () => void) => void
  ): void {
    const outgoingFlows = this.#outgoingFlows.drain();
    const incomingFlows = this.#incomingFlows.drain();

    this.#remoteClose.clear();
    clearSession();
    this.#messageQueue.clear();
    this.output.clear();
    this.#fragments.clear();
    runTeardown(() => this.#deadlines.clear());

    const error = ChannelError.createChannelEnd(reason);

    for (const flow of outgoingFlows) flow.end(error);
    // From here on, user code can begin the next session, so only state detached above may be changed.
    if (connection !== undefined) runTeardown(() => this.output.release(connection));
    for (const flow of incomingFlows) flow.end(reason);
  }
}
