import { MAX_ALIASES, SliceKeyKind, type SliceKey } from '../../frame/key.js';
import { Route } from '../../frame/route.js';

const FIRST_ALIAS = 1;

export class OutboundAliasTable {
  readonly #aliasesByPeer = new Map<number, Map<number, number>>();
  readonly #vacantAliases: number[] = [];
  readonly #releasedRoutes: Route[] = [];
  /** Routes whose alias is announced in a batch that isn't committed yet. */
  readonly #announcedRoutes: Route[] = [];
  #nextAlias = FIRST_ALIAS;

  assignKey(route: Route): SliceKey {
    const { connection } = route;

    if (connection === undefined) return { kind: SliceKeyKind.NoAlias, route };

    const peerKey = Route.getPeerKey(route);
    let connections = this.#aliasesByPeer.get(peerKey);
    const knownAlias = connections?.get(connection);

    if (knownAlias !== undefined) return { kind: SliceKeyKind.Alias, alias: knownAlias };

    const alias = this.#allocateAlias();

    if (alias === undefined) return { kind: SliceKeyKind.NoAlias, route };
    if (connections === undefined) {
      connections = new Map();
      this.#aliasesByPeer.set(peerKey, connections);
    }

    connections.set(connection, alias);
    this.#announcedRoutes.push(route);

    return { kind: SliceKeyKind.Announcement, alias, route };
  }

  release(route: Route): void {
    this.#releasedRoutes.push(route);
  }

  commit(): void {
    this.#announcedRoutes.length = 0;
    this.#reclaimAliases(this.#releasedRoutes);
  }

  /** The peer never receives the announcements of a discarded batch, so the next batch has to repeat them. */
  rollBack(): void {
    this.#reclaimAliases(this.#announcedRoutes);
  }

  #reclaimAliases(routes: Route[]): void {
    if (routes.length === 0) return;
    for (const route of routes) {
      if (route.connection === undefined) continue;

      const connections = this.#aliasesByPeer.get(Route.getPeerKey(route));
      const alias = connections?.get(route.connection);

      if (alias === undefined) continue;
      connections!.delete(route.connection);
      this.#vacantAliases.push(alias);
    }

    routes.length = 0;
  }

  clear(): void {
    this.#aliasesByPeer.clear();
    this.#vacantAliases.length = 0;
    this.#releasedRoutes.length = 0;
    this.#announcedRoutes.length = 0;
    this.#nextAlias = FIRST_ALIAS;
  }

  #allocateAlias(): number | undefined {
    if (this.#vacantAliases.length > 0) {
      const smallest = Math.min(...this.#vacantAliases);

      this.#vacantAliases.splice(this.#vacantAliases.indexOf(smallest), 1);

      return smallest;
    }

    if (this.#nextAlias > MAX_ALIASES) return undefined;

    return this.#nextAlias++;
  }
}
