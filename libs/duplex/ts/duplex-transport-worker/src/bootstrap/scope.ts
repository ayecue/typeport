import type { Transport } from '@typeport/duplex-transport';

import { Cleanup } from '../cleanup.js';
import type { BootstrapPorts, ChannelDescriptor } from './ports.js';

/** Runs before any port starts, so that the first message finds every channel registered. */
export type ScopeSetup<T> = (ports: BootstrapPorts) => T;

/** The started ports of one bootstrap message, with the result of its setup. */
export class WorkerScope<T = unknown> {
  readonly handles: T;
  readonly transport: Transport;
  readonly #ports: BootstrapPorts;

  private constructor(ports: BootstrapPorts, handles: T) {
    this.#ports = ports;
    this.handles = handles;
    this.transport = ports.mainTransport;
  }

  static start<T>(ports: BootstrapPorts, setup: ScopeSetup<T>): WorkerScope<T> {
    try {
      const handles = setup(ports);

      if (typeof (handles as { then?: unknown } | null | undefined)?.then === 'function')
        throw new TypeError('the setup of a worker must be synchronous');
      ports.seal();

      const scope = new WorkerScope(ports, handles);

      ports.start();

      return scope;
    } catch (error) {
      new Cleanup().run(() => ports.dispose());
      throw error;
    }
  }

  findPortTransport(channel: ChannelDescriptor): Transport | undefined {
    return this.#ports.findTransport(channel);
  }

  findTransport(channel: ChannelDescriptor): Transport {
    return this.findPortTransport(channel) ?? this.transport;
  }

  /** Ends every transport of the scope and closes its ports. */
  dispose(): void {
    this.#ports.dispose();
  }
}
