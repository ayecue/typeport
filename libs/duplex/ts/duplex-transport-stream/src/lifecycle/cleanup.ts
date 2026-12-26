import { handleError } from '@typeport/handle-error';

export class Cleanup {
  constructor(private readonly driver: object) {}

  run(...actions: (() => void)[]): void {
    let failure: { error: unknown } | undefined;

    for (const action of actions) {
      try {
        action();
      } catch (error) {
        if (failure === undefined) failure = { error };
        else this.#report(error);
      }
    }

    if (failure !== undefined) throw failure.error;
  }

  abort(action: () => void): void {
    try {
      action();
    } catch (error) {
      this.#report(error);
    }
  }

  #report(error: unknown): void {
    try {
      handleError(error, this.driver);
    } catch (handlerError) {
      // A broken driver handler must not interrupt teardown or replace the first failure.
      handleError(handlerError, null);
    }
  }
}
