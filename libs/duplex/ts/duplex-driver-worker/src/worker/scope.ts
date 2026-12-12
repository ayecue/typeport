import { Transport, type Protocol } from '@typeport/duplex-core';

import { MessageTargetDriver } from '../driver/message-target-driver.js';
import type { MessageEventLike, MessageListener, MessageTarget } from '../driver/message-target.js';

export class WorkerScope {
  readonly transport: Transport;
  readonly #relays: ReadonlyMap<number, Transport>;

  private constructor(transport: Transport, relays: ReadonlyMap<number, Transport>) {
    this.transport = transport;
    this.#relays = relays;
  }

  static accept(scope: MessageTarget): Promise<WorkerScope> {
    return new Promise((resolve) => {
      const handlePorts: MessageListener = (event) => {
        const workerScope = WorkerScope.#readScope(event);

        if (workerScope === undefined) return;
        scope.removeEventListener('message', handlePorts);
        resolve(workerScope);
      };

      scope.addEventListener('message', handlePorts);
      scope.start?.();
    });
  }

  static listen(scope: MessageTarget, handleScope: (scope: WorkerScope) => void): () => void {
    const handlePorts: MessageListener = (event) => {
      const workerScope = WorkerScope.#readScope(event);

      if (workerScope === undefined) return;
      handleScope(workerScope);
    };

    scope.addEventListener('message', handlePorts);
    scope.start?.();

    return () => scope.removeEventListener('message', handlePorts);
  }

  static #readScope({ data, ports = [] }: MessageEventLike): WorkerScope | undefined {
    const [localPort, ...relayPorts] = ports;

    if (!(data instanceof Uint32Array) || localPort === undefined || relayPorts.length !== data.length)
      return undefined;

    const relays = new Map(
      relayPorts.map((port, index) => [data[index]!, new Transport(new MessageTargetDriver(port))] as const)
    );

    return new WorkerScope(new Transport(new MessageTargetDriver(localPort)), relays);
  }

  findPortTransport(protocol: Protocol): Transport | undefined {
    return this.#relays.get(protocol.channelId);
  }

  findTransport(protocol: Protocol): Transport {
    return this.#relays.get(protocol.channelId) ?? this.transport;
  }
}
