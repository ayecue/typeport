import type { ErrorCode } from '@typeport/duplex-core';
import type { TransportOptions } from '@typeport/duplex-transport';

/** Whatever feeds a transferred port, such as a relay. */
export interface PortOwner {
  close(reason: ErrorCode): void;
}

export interface PortDeclaration {
  readonly channelId: number;
  readonly port: MessagePort;
  /** The host closes the owner with the worker, and the port with it if the transfer fails. */
  readonly owner?: PortOwner;
}

export interface WorkerHostOptions {
  readonly ports?: readonly PortDeclaration[];
  readonly transport?: TransportOptions;
}
