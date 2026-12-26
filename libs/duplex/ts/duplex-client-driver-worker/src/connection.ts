import {
  PortDriver,
  WorkerHost,
  type ChannelFactoryTable,
  type ClosableChannel,
  type MessageTarget,
  type NodeWorkerLike,
  type PreparedPort,
  type WorkerAttachment,
  type WorkerLike
} from '@typeport/duplex-transport-worker';

import { clientWorkerAttachment } from './attachment.js';
import type { ClientWorkerHostOptions, ClientWorkerOptions } from './options.js';

export class ClientWorkerDriver {
  /** Takes a port whose other end another transport uses. Register the channels before `start`. */
  static adopt(target: MessageTarget, options: ClientWorkerOptions = {}): PreparedPort {
    return PortDriver.prepare(target, ClientWorkerDriver.#resolveAttachments(options), options.transport);
  }

  /** Transfers the ports to the worker once every factory has registered its channel. */
  static connect<C extends Record<string, ClosableChannel>>(
    worker: WorkerLike | NodeWorkerLike,
    factories: ChannelFactoryTable<C>,
    options: ClientWorkerHostOptions = {}
  ): WorkerHost<C> {
    return new WorkerHost(worker, ClientWorkerDriver.#resolveAttachments(options), factories, options);
  }

  static #resolveAttachments({ additionalAttachments = [] }: ClientWorkerOptions): WorkerAttachment[] {
    return [clientWorkerAttachment, ...additionalAttachments];
  }
}
