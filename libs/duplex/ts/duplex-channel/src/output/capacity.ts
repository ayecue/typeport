import type { CapacityAccess } from '@typeport/duplex-transport/endpoint';
import type { Connection } from '../connection/lifecycle.js';
import type { IncomingFlowTable } from '../flows/inbound/table.js';
import type { ChannelOutput } from './frames.js';
import type { MessageQueue } from './queue.js';
import type { MessageSender } from './sender.js';

/** Resumes the output of a connection once the transport has capacity. */
export class ChannelCapacity {
  readonly #transport: CapacityAccess;
  readonly #connection: Connection;
  readonly #messageQueue: MessageQueue;
  readonly #output: ChannelOutput;
  readonly #sender: MessageSender;
  readonly #flows: IncomingFlowTable;

  constructor(
    transport: CapacityAccess,
    connection: Connection,
    messageQueue: MessageQueue,
    output: ChannelOutput,
    sender: MessageSender,
    flows: IncomingFlowTable
  ) {
    this.#transport = transport;
    this.#connection = connection;
    this.#messageQueue = messageQueue;
    this.#output = output;
    this.#sender = sender;
    this.#flows = flows;
  }

  get hasPendingOutput(): boolean {
    return (
      this.#output.hasDeferredFrames ||
      (this.#connection.activeId !== undefined && this.#messageQueue.size > 0) ||
      this.#flows.hasPendingWrite
    );
  }

  requestCapacity(): void {
    this.#output.requestCapacity();
  }

  prepareResponseWrite(): boolean {
    return this.#output.flushDeferredFrames() && this.#transport.hasCapacity;
  }

  tryAcquireBuildSlot(): boolean {
    return this.#output.flushDeferredFrames() && this.#transport.tryAcquireBuildSlot();
  }

  releaseBuildSlot(): void {
    this.#transport.releaseBuildSlot();
  }

  requestBuildSlot(): void {
    this.#transport.requestBuildSlot();
  }

  resumeWrites(): void {
    if (!this.#output.takeCapacityRequest()) return;
    if (!this.#output.flushDeferredFrames()) return;
    if (!this.#sender.flushQueue()) return;
    this.#flows.resumeWrite();
    if (!this.#flows.hasPendingWrite) return;
    this.requestCapacity();
  }
}
