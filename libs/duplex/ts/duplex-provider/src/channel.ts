import { Channel } from '@typeport/duplex-channel';
import { Role, type PeerOf, type Protocol } from '@typeport/duplex-core';
import type { Transport } from '@typeport/duplex-transport';
import { ProviderSession, type ProviderSender, type ProviderSnapshot } from '@typeport/duplex-provider-strategy';
import { ProviderBatchPolicy } from '@typeport/duplex-provider-strategy-batch';
import type { ProviderState } from './connection/state.js';
import type { ProviderOptions } from './options.js';
import { ProviderSetup } from './setup.js';

/** Code generated for the runtime contract 1.0 imports this constant, so a runtime without it fails to load. */
export const GENERATED_CODE_1_0 = true;

export abstract class ProviderChannel<P extends Protocol, L extends PeerOf<P>>
  extends Channel<P, L, ProviderState>
  implements ProviderSender<ProviderSnapshot<P>>
{
  protected constructor(transport: Transport, protocol: P, peer: L, options?: ProviderOptions<P, L>) {
    const config = ProviderSetup.validate(protocol, peer, options);
    const { driver } = transport;

    Channel.checkSupport(driver, protocol, Role.Provider);

    const setup = new ProviderSetup(driver, protocol, options, config);

    super(
      transport,
      protocol,
      peer,
      setup.role,
      setup.settings,
      new ProviderBatchPolicy(protocol, setup.settings),
      setup.routers
    );
  }

  getProviderSender(): ProviderSession<ProviderSnapshot<P>> {
    return new ProviderSession(this.getDeliverySender(Role.Provider));
  }
}
