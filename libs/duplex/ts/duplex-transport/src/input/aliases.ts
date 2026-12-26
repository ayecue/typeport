import { MAX_ALIASES, SliceKeyKind, type SliceKey } from '../frame/key.js';
import type { Route } from '../frame/route.js';

export class InboundAliasTable {
  readonly #routes = new Map<number, Route>();

  getRoute(key: SliceKey): Route | undefined {
    switch (key.kind) {
      case SliceKeyKind.NoAlias:
        return key.route;
      case SliceKeyKind.Announcement:
        if (key.alias <= MAX_ALIASES) this.#routes.set(key.alias, key.route);

        return key.route;
      case SliceKeyKind.Alias:
        return this.#routes.get(key.alias);
    }
  }

  clear(): void {
    this.#routes.clear();
  }
}
