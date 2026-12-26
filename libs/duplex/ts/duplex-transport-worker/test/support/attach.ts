import { Relay } from '@typeport/duplex-relay';
import { Role } from '@typeport/duplex-core';
import { Transport, type TransportOptions } from '@typeport/duplex-transport';

import {
  PortDriver,
  WorkerAttachment,
  WorkerBootstrap,
  WorkerHost,
  type BootstrapPorts,
  type ChannelFactoryTable,
  type ClosableChannel,
  type MessageTarget,
  type PortDeclaration,
  type WorkerHostOptions,
  type WorkerLike,
  type WorkerScope
} from '../../src/index.js';

export const CLIENT = WorkerAttachment.create(Role.Client);
export const PROVIDER = WorkerAttachment.create(Role.Provider);
export const BOTH = [CLIENT, PROVIDER];

export function createDriver(target: MessageTarget): PortDriver {
  return new PortDriver(target, BOTH);
}

export function startTransport(driver: PortDriver, options?: TransportOptions): Transport {
  const owner = Transport.prepare(driver, options);

  owner.start();

  return owner.transport;
}

export function createHost<C extends Record<string, ClosableChannel>>(
  worker: WorkerLike,
  factories: ChannelFactoryTable<C>,
  options?: WorkerHostOptions
): WorkerHost<C> {
  return new WorkerHost(worker, BOTH, factories, options);
}

export function claimAll(ports: BootstrapPorts, resolveOptions?: () => TransportOptions): void {
  for (const channelId of ports.channelIds) ports.claimChannel(channelId, BOTH, resolveOptions?.());
  ports.claimMain(BOTH, resolveOptions?.());
}

export function acceptScope(
  target: MessageTarget,
  options?: TransportOptions | (() => TransportOptions)
): Promise<WorkerScope<void>> {
  const resolveOptions = typeof options === 'function' ? options : () => options ?? {};

  return WorkerBootstrap.accept(target, (ports) => claimAll(ports, resolveOptions));
}

export function dispatchBootstrap(channelIds: Uint32Array, ports: MessagePort[], scope: MessagePort): void {
  scope.dispatchEvent(new MessageEvent('message', { data: channelIds, ports }));
}

/** An application's relay. The host only sees its port and owner. */
export function declareRelay(transport: Transport, channelId: number, localRole: Role): PortDeclaration {
  const relay = Relay.attach(transport, channelId, localRole);

  return { channelId, port: relay.port, owner: relay };
}
