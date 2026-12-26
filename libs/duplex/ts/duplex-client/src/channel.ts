import { Channel, ConnectionStateKind } from '@typeport/duplex-channel';
import { Role, type AckOf, type PeerOf, type Protocol, type RefusalOf } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';
import type { Callback, Disposable } from '@typeport/duplex-channel/endpoint';
import { ClientSession, type ClientSender, type ClientSnapshot } from '@typeport/duplex-client-strategy';
import { ClientBatchPolicy } from '@typeport/duplex-client-strategy-batch';
import type { ConnectionFailure } from './connection/failure.js';
import type { ClientState } from './connection/state.js';
import type { ClientArguments, ClientOptions } from './options.js';
import { ClientSetup } from './setup.js';

/** Code generated for the runtime contract 1.0 imports this constant, so a runtime without it fails to load. */
export const GENERATED_CODE_1_0 = true;

export abstract class ClientChannel<P extends Protocol, L extends PeerOf<P>>
  extends Channel<P, L, ClientState<AckOf<P>, RefusalOf<P> | undefined>>
  implements ClientSender<ClientSnapshot<P>>
{
  protected constructor(
    transport: Transport,
    protocol: P,
    peer: L,
    ...[options]: ClientArguments<ClientOptions<P, L>>
  ) {
    const open = ClientSetup.validate(protocol, peer, options);
    const { driver } = transport;

    Channel.checkSupport(driver, protocol, Role.Client);

    const setup = new ClientSetup(driver, protocol, options, open);

    super(
      transport,
      protocol,
      peer,
      setup.role,
      setup.settings,
      new ClientBatchPolicy(protocol, setup.settings),
      setup.routers
    );
  }

  getClientSender(): ClientSession<ClientSnapshot<P>> {
    return new ClientSession(this.getDeliverySender(Role.Client));
  }

  subscribeFailure(hook: Callback<[ConnectionFailure<RefusalOf<P> | undefined>]>): Disposable {
    return this.subscribeState(ConnectionStateKind.Failure, hook);
  }
}
