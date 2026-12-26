import type { ErrorCode } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';

export interface ClosableChannel {
  close(reason?: ErrorCode): void;
}

export type ChannelFactory<C extends ClosableChannel = ClosableChannel> = (transport: Transport) => C;

export type ChannelFactoryTable<C extends Record<string, ClosableChannel>> = {
  readonly [K in keyof C]: ChannelFactory<C[K]>;
};
