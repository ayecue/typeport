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

import { providerWorkerAttachment } from './attachment.js';
import type { ProviderWorkerHostOptions, ProviderWorkerOptions } from './options.js';

export class ProviderWorkerDriver {
  /** Takes a port whose other end another transport uses. Register the channels before `start`. */
  static adopt(target: MessageTarget, options: ProviderWorkerOptions = {}): PreparedPort {
    return PortDriver.prepare(target, ProviderWorkerDriver.#resolveAttachments(options), options.transport);
  }

  /** Transfers the ports to the worker once every factory has registered its channel. */
  static connect<C extends Record<string, ClosableChannel>>(
    worker: WorkerLike | NodeWorkerLike,
    factories: ChannelFactoryTable<C>,
    options: ProviderWorkerHostOptions = {}
  ): WorkerHost<C> {
    return new WorkerHost(worker, ProviderWorkerDriver.#resolveAttachments(options), factories, options);
  }

  static #resolveAttachments({ additionalAttachments = [] }: ProviderWorkerOptions): WorkerAttachment[] {
    return [providerWorkerAttachment, ...additionalAttachments];
  }
}
