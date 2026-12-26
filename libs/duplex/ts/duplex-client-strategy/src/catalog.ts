import { Role, type IMessage, type Protocol } from '@typeport/duplex-core';
import { OutgoingCatalog, type KeyedType } from '@typeport/duplex-strategy';

export type ClientSnapshot<P extends Protocol> = Extract<P['messages'][Role.Provider][number], KeyedType>;

export class ClientCatalog extends OutgoingCatalog<IMessage> {
  constructor(protocol: Protocol) {
    super(protocol.messages[Role.Provider], Role.Client, protocol.version.major, protocol.version.minor);
  }
}
