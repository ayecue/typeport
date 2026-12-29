import type { KeyedType } from '@typeport/duplex-strategy';
import type { ClientSession } from './session.js';

export interface ClientSender<T extends KeyedType> {
  getClientSender(): ClientSession<T>;
}
