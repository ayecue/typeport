export enum RegistrationStatus {
  Registered,
  Full,
  Disabled,
  Retired
}

export interface RegistrationHandle {
  /**
   * Changes when the sampler releases the reader: to `retired` once its source ended and was exported or it was
   * unregistered, to `disabled` once the sampler stopped or its sink became unavailable.
   */
  readonly status: RegistrationStatus;
  readonly localId: number | undefined;
  unregister(): void;
}

/** Outlives the reader that it registered, so it must not refer to it. */
export class Registration implements RegistrationHandle {
  readonly localId: number;
  readonly #unregister: (registration: Registration) => void;
  #status: RegistrationStatus = RegistrationStatus.Registered;

  constructor(localId: number, unregister: (registration: Registration) => void) {
    this.localId = localId;
    this.#unregister = unregister;
  }

  get status(): RegistrationStatus {
    return this.#status;
  }

  retire(): void {
    this.#status = RegistrationStatus.Retired;
  }

  disable(): void {
    this.#status = RegistrationStatus.Disabled;
  }

  unregister(): void {
    this.#unregister(this);
  }
}
