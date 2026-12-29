import type { OutgoingCatalog } from '@typeport/duplex-strategy';
import { ChannelError } from '@typeport/duplex-transport';
import type { Session } from '../session/identity.js';
import type { IMessage } from '@typeport/duplex-core';
import type { Connection } from '../connection/lifecycle.js';
import type { ChannelOutput } from '../output/frames.js';

/** Finds the route for keyed deliveries, which need a session of the native major. */
export class DeliveryRoute {
  readonly #catalog: OutgoingCatalog<IMessage>;
  readonly #connection: Connection;
  readonly #output: ChannelOutput;

  constructor(catalog: OutgoingCatalog<IMessage>, connection: Connection, output: ChannelOutput) {
    this.#catalog = catalog;
    this.#connection = connection;
    this.#output = output;
  }

  find(session: Session | undefined, type?: IMessage): number | undefined {
    if (!session?.sendSession.native || !this.#output.canWriteSession(session)) return undefined;
    if (type !== undefined && !this.#catalog.supportsSnapshot(type, session.sendSession)) return undefined;
    if (!this.#output.canWriteSession(session)) return undefined;

    return this.#connection.activeId;
  }

  require(session: Session | undefined, type?: IMessage): number {
    const route = this.find(session, type);

    if (route === undefined) throw ChannelError.createUnavailable();

    return route;
  }
}
