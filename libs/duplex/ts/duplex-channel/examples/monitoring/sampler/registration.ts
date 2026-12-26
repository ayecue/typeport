export type RegistrationStatus = 'registered' | 'full' | 'disabled' | 'retired';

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
  #status: RegistrationStatus = 'registered';

  constructor(localId: number, unregister: (registration: Registration) => void) {
    this.localId = localId;
    this.#unregister = unregister;
  }

  get status(): RegistrationStatus {
    return this.#status;
  }

  retire(): void {
    this.#status = 'retired';
  }

  disable(): void {
    this.#status = 'disabled';
  }

  unregister(): void {
    this.#unregister(this);
  }
}
