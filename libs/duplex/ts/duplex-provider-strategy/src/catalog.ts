import { Role, type IMessage, type Protocol } from '@typeport/duplex-core';
import { OutgoingCatalog, type KeyedType } from '@typeport/duplex-strategy';

export type ProviderSnapshot<P extends Protocol> = Extract<P['messages'][Role.Client][number], KeyedType>;

export class ProviderCatalog extends OutgoingCatalog<IMessage> {
  constructor(protocol: Protocol) {
    super(protocol.messages[Role.Client], Role.Provider, protocol.version.major, protocol.version.minor);
  }
}
