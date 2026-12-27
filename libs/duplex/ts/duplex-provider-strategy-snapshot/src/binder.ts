import type { ProviderSender } from '@typeport/duplex-provider-strategy';
import type { KeyedType } from '@typeport/duplex-strategy';
import type { SnapshotOptions } from '@typeport/duplex-strategy-snapshot';
import { ProviderSnapshotBinding } from './binding.js';

export class ProviderSnapshotBinder {
  static bind<T extends KeyedType, K extends T>(
    sender: ProviderSender<T>,
    type: K,
    options: SnapshotOptions
  ): ProviderSnapshotBinding<K> {
    return new ProviderSnapshotBinding<K>(sender.getProviderSender(), type, options);
  }
}
