declare const signature: unique symbol;

export class ObservationFactory<Scope extends string, Create> {
  // Emitted declarations erase the types of private fields. Preserve the scope and callback type for consumers.
  declare readonly [signature]: readonly [Scope, Create];
  readonly #scope: Scope;
  readonly #create: Create;

  constructor(scope: Scope, create: Create) {
    this.#scope = scope;
    this.#create = create;
    Object.freeze(this);
  }

  static resolve<S extends string, C>(scope: S, factory: ObservationFactory<S, C> | undefined): C | undefined {
    if (factory === undefined) return undefined;
    if (factory.#scope !== scope) throw new TypeError(`expected a ${scope} observation factory`);

    return factory.#create;
  }
}
