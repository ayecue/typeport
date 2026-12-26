import { ClientWorkerDriver } from '@typeport/duplex-client-driver-worker';
import type { ConnectionActive, ConnectionEnd } from '@typeport/duplex-channel';
import type { Transport } from '@typeport/duplex-transport';
import { Add, UserChannel } from './calculator.client.js';

type Check<T extends true> = T;
type Members<T, K extends PropertyKey> = [keyof T] extends [K] ? ([K] extends [keyof T] ? true : false) : false;
type IsReadonly<T> = (<U>() => U extends T ? 1 : 2) extends <U>() => U extends Readonly<T> ? 1 : 2 ? true : false;

export type TransportApi = Check<
  Members<
    Transport,
    | 'driver'
    | 'endReason'
    | 'registerStrategy'
    | 'getDeliveryStats'
    | 'drain'
    | 'pauseReading'
    | 'resumeReading'
    | 'closeAll'
  >
>;
export type StartApi = Check<Members<typeof Transport, 'prototype' | 'prepare'>>;
export type PrivateConstructor = Check<typeof Transport extends new (...args: never[]) => unknown ? false : true>;
export type ActiveApi = Check<
  Members<ConnectionActive, 'kind' | 'id' | 'reason' | 'openId' | 'version' | 'ack' | 'deprecation'>
>;
export type EndApi = Check<Members<ConnectionEnd, 'kind' | 'reason'>>;
export type ActiveFields = Check<IsReadonly<ConnectionActive>>;
export type EndFields = Check<IsReadonly<ConnectionEnd>>;
// The channel exports both connection states as types only.
export type StateExports = Check<
  Extract<'ConnectionActive' | 'ConnectionEnd', keyof typeof import('@typeport/duplex-channel')> extends never
    ? true
    : false
>;
// @ts-expect-error Scheduling is private.
export type Hub = import('@typeport/duplex-core').Hub;

export async function add(port: MessagePort): Promise<bigint> {
  const owner = ClientWorkerDriver.adopt(port);

  try {
    const user = new UserChannel(owner.transport);

    owner.start();

    return await user.send(new Add({ a: 20n, b: 22n }));
  } finally {
    owner.dispose();
  }
}
