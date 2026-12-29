import type { Protocol } from '@typeport/duplex-core';
import type { Transport, TransportOptions } from '@typeport/duplex-transport';

import type { WorkerAttachment } from '../attachment.js';
import { Cleanup } from '../cleanup.js';
import { PortDriver, type PreparedPort } from '../port/driver.js';
import type { MessageEventLike } from '../port/target.js';

export type ChannelDescriptor = number | Pick<Protocol, 'channelId'>;

export function resolveChannelId(channel: ChannelDescriptor): number {
  return typeof channel === 'number' ? channel : channel.channelId;
}

/** The ports of one bootstrap message. Each must be claimed with the roles its channels can have here. */
export class BootstrapPorts {
  readonly #mainPort: MessagePort;
  readonly #channelPorts: ReadonlyMap<number, MessagePort>;
  readonly #owners = new Map<MessagePort, PreparedPort>();
  #isSealed = false;
  #isDisposed = false;

  private constructor(mainPort: MessagePort, channelPorts: ReadonlyMap<number, MessagePort>) {
    this.#mainPort = mainPort;
    this.#channelPorts = channelPorts;
  }

  /** Uint32Array is reserved for bootstrap IDs, including when a sender omits the required main port. */
  static parse({ data, ports = [] }: MessageEventLike): BootstrapPorts | undefined {
    if (!(data instanceof Uint32Array)) return undefined;

    const [mainPort, ...channelPorts] = ports;
    const portsByChannel = new Map(channelPorts.map((port, index) => [data[index]!, port] as const));

    if (mainPort !== undefined && channelPorts.length === data.length && portsByChannel.size === data.length)
      return new BootstrapPorts(mainPort, portsByChannel);

    const cleanup = new Cleanup();

    for (const port of ports) cleanup.run(() => port.close());
    throw new TypeError('the bootstrap message must declare one distinct channel for each port');
  }

  get channelIds(): number[] {
    return [...this.#channelPorts.keys()];
  }

  claimMain(attachments: readonly WorkerAttachment[], options?: TransportOptions): Transport {
    return this.#claim(this.#mainPort, attachments, options);
  }

  claimChannel(
    channel: ChannelDescriptor,
    attachments: readonly WorkerAttachment[],
    options?: TransportOptions
  ): Transport {
    const channelId = resolveChannelId(channel);
    const port = this.#channelPorts.get(channelId);

    if (port === undefined) throw new RangeError(`the host declared no port for the channel ${channelId}`);

    return this.#claim(port, attachments, options);
  }

  #claim(port: MessagePort, attachments: readonly WorkerAttachment[], options?: TransportOptions): Transport {
    if (this.#isSealed) throw new Error('Ports can only be claimed during the setup');
    if (this.#owners.has(port)) throw new Error('The port was already claimed');

    const owner = PortDriver.prepare(port, attachments, options);

    this.#owners.set(port, owner);

    return owner.transport;
  }

  /** Ends the setup, after which each owner can start. */
  seal(): void {
    this.#isSealed = true;
    if (!this.#owners.has(this.#mainPort)) throw new Error('The main port was not claimed');
    for (const [channelId, port] of this.#channelPorts)
      if (!this.#owners.has(port)) throw new Error(`The port of the channel ${channelId} was not claimed`);
  }

  start(): void {
    for (const owner of this.#owners.values()) owner.start();
  }

  get mainTransport(): Transport {
    return this.#owners.get(this.#mainPort)!.transport;
  }

  findTransport(channel: ChannelDescriptor): Transport | undefined {
    const port = this.#channelPorts.get(resolveChannelId(channel));

    return port === undefined ? undefined : this.#owners.get(port)?.transport;
  }

  dispose(): void {
    if (this.#isDisposed) return;
    this.#isDisposed = true;

    const cleanup = new Cleanup();

    this.#isSealed = true;
    for (const owner of this.#owners.values()) cleanup.run(() => owner.dispose());
    for (const port of [this.#mainPort, ...this.#channelPorts.values()]) cleanup.run(() => port.close());
    cleanup.throwOnFailure();
  }
}
