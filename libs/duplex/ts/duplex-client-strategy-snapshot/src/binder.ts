import type { ClientSender } from '@typeport/duplex-client-strategy';
import type { KeyedType } from '@typeport/duplex-strategy';
import type { SnapshotOptions } from '@typeport/duplex-strategy-snapshot';
import { ClientSnapshotBinding } from './binding.js';

export class ClientSnapshotBinder {
  static bind<T extends KeyedType, K extends T>(
    sender: ClientSender<T>,
    type: K,
    options: SnapshotOptions
  ): ClientSnapshotBinding<K> {
    return new ClientSnapshotBinding<K>(sender.getClientSender(), type, options);
  }
}
