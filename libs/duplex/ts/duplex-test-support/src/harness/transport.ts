import { Transport, type Driver, type TransportOptions } from '@typeport/duplex-transport';

/** Exercises attachment to an already running transport. */
export function startTransport(driver: Driver, options?: TransportOptions): Transport {
  const owner = Transport.prepare(driver, options);

  owner.start();

  return owner.transport;
}
