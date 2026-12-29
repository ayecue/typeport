import { ErrorCode } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';

import type { WorkerAttachment } from '../attachment.js';
import { Cleanup } from '../cleanup.js';
import { PortDriver, type PreparedPort } from '../port/driver.js';
import type { ChannelFactoryTable, ClosableChannel } from './channel.js';
import { PortDeclarations } from './declarations.js';
import type { WorkerHostOptions } from './options.js';
import { WorkerLink } from './worker/link.js';
import type { NodeWorkerLike, WorkerLike } from './worker/target.js';

const OUTPUT_TIMEOUT_MS = 1000;

export class WorkerHost<C extends Record<string, ClosableChannel>> {
  readonly channels: { readonly [K in keyof C]: C[K] };

  readonly transport: Transport;
  readonly closeEvent: Promise<ErrorCode>;
  readonly #link: WorkerLink;
  readonly #declarations: PortDeclarations;
  readonly #localPort: MessagePort;
  readonly #owner: PreparedPort;
  readonly #channels: ClosableChannel[] = [];

  #isClosed = false;
  #resolveCloseEvent!: (reason: ErrorCode) => void;

  constructor(
    worker: WorkerLike | NodeWorkerLike,
    attachments: readonly WorkerAttachment[],
    factories: ChannelFactoryTable<C>,
    { ports = [], transport: transportOptions }: WorkerHostOptions = {}
  ) {
    this.#declarations = new PortDeclarations(ports);
    this.#link = new WorkerLink(worker, {
      handleError: () => this.#end(ErrorCode.Panic),
      handleExit: () => this.#end(ErrorCode.ConnectionLoss)
    });
    this.closeEvent = new Promise((resolve) => {
      this.#resolveCloseEvent = resolve;
    });

    const { port1, port2 } = new MessageChannel();
    let owner: PreparedPort | undefined;

    this.#localPort = port1;
    try {
      owner = PortDriver.prepare(port1, attachments, transportOptions);
      this.#owner = owner;
      this.transport = owner.transport;
      this.channels = this.#createChannels(factories);

      // Caller-owned ports cannot be recovered after transfer. Finish local setup first.
      this.#link.attach();
      this.#link.transfer(this.#declarations.channelIds, [port2, ...this.#declarations.ports]);
      // The worker can fail while it receives the ports.
      if (!this.#isClosed) owner.start();
    } catch (error) {
      const cleanup = new Cleanup();

      this.#release(cleanup, ErrorCode.ClosedChannel);
      cleanup.run(() => owner?.dispose());
      this.#declarations.closeOwnedPorts(cleanup);
      cleanup.run(() => port1.close());
      cleanup.run(() => port2.close());
      this.#resolveCloseEvent(ErrorCode.ClosedChannel);
      throw error;
    }
  }

  #createChannels(factories: ChannelFactoryTable<C>): C {
    const channels: Partial<Record<keyof C, ClosableChannel>> = {};

    for (const name of Object.keys(factories) as (keyof C)[]) {
      const channel = factories[name](this.transport);

      if (typeof channel?.close !== 'function') throw new TypeError(`"${String(name)}" didn't return a channel`);
      this.#channels.push(channel);
      channels[name] = channel;
    }

    return channels as C;
  }

  /** Opens a further main port to the worker, for the host of another worker. */
  open(): MessagePort {
    if (this.#isClosed) throw new Error('The worker host is closed');

    const { port1, port2 } = new MessageChannel();

    try {
      this.#link.transfer(new Uint32Array(), [port2]);
    } catch (error) {
      const cleanup = new Cleanup();

      cleanup.run(() => port1.close());
      cleanup.run(() => port2.close());
      throw error;
    }

    return port1;
  }

  close(): void {
    this.#end(ErrorCode.ClosedChannel);
  }

  #end(reason: ErrorCode): void {
    if (this.#isClosed) return;

    const cleanup = new Cleanup();

    this.#release(cleanup, reason);
    this.#resolveCloseEvent(reason);
    if (reason === ErrorCode.ClosedChannel) cleanup.run(() => this.#link.terminate());
    if (cleanup.hasFailed || reason === ErrorCode.ConnectionLoss) cleanup.run(() => this.#dispose());
    else this.#disposeAfterOutput();
    cleanup.throwOnFailure();
  }

  /** A failed worker of a browser still runs, and can receive the last `Close` of each channel. */
  #disposeAfterOutput(): void {
    const dispose = (): void => this.#dispose();

    // Not every browser reports that the port of a terminated worker closed.
    this.transport.drain(AbortSignal.timeout(OUTPUT_TIMEOUT_MS)).then(dispose, dispose);
  }

  #dispose(): void {
    const cleanup = new Cleanup();

    cleanup.run(() => this.#owner.dispose());
    cleanup.run(() => this.#localPort.close());
    cleanup.throwOnFailure();
  }

  #release(cleanup: Cleanup, reason: ErrorCode): void {
    if (this.#isClosed) return;
    this.#isClosed = true;
    cleanup.run(() => this.#link.detach());
    for (const channel of this.#channels) cleanup.run(() => channel.close(reason));
    this.#declarations.closeOwners(cleanup, reason);
  }
}
