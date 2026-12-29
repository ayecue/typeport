import type { KeyedType } from '@typeport/duplex-strategy';
import type { ProviderSession } from './session.js';

export interface ProviderSender<T extends KeyedType> {
  getProviderSender(): ProviderSession<T>;
}
