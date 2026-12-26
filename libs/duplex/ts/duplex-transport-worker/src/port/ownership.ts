import { shareInRealm } from '../realm.js';

export const PortOwnership = shareInRealm('ownership', () => {
  const owners = new WeakMap<object, { releaseIfIdle?: () => void }>();

  return {
    hasOwner(port: object): boolean {
      return owners.has(port);
    },

    /** Only another transport can replace an idle transport. Bootstrap subscriptions are exclusive. */
    acquire(port: object, releaseIfIdle?: () => void): () => void {
      if (releaseIfIdle !== undefined) owners.get(port)?.releaseIfIdle?.();

      const current = owners.get(port);

      if (current !== undefined)
        throw new Error(
          current.releaseIfIdle === undefined
            ? 'The target already has a bootstrap listener'
            : 'The port already has an active transport'
        );

      const owner = { releaseIfIdle };

      owners.set(port, owner);

      return () => {
        if (owners.get(port) !== owner) return;
        owners.delete(port);
      };
    }
  };
});
