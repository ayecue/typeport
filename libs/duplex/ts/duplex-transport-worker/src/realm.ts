/** Independently bundled role drivers can still refer to the same port. */
export function shareInRealm<T extends object>(name: string, create: () => T): Readonly<T> {
  const key = Symbol.for(`@typeport/duplex-transport-worker/v1/${name}`);
  const realm = globalThis as typeof globalThis & { [key: symbol]: Readonly<T> };

  if (!Object.hasOwn(realm, key)) Object.defineProperty(realm, key, { value: Object.freeze(create()) });

  return realm[key];
}
