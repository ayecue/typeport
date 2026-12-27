import { Cleanup } from '../cleanup.js';
import { PortOwnership } from '../port/ownership.js';
import type { MessageEventLike, MessageListener, MessageTarget } from '../port/target.js';
import { BootstrapPorts } from './ports.js';
import { WorkerScope, type ScopeSetup } from './scope.js';

export interface ListenOptions<T> {
  readonly setup: ScopeSetup<T>;
  /** Throwing releases the scope and all of its ports before reporting the error. */
  handleScope?(scope: WorkerScope<T>): void;
  /** Without it, the target reports the error of a failed bootstrap as uncaught. */
  handleError?(error: unknown): void;
}

/** Takes the ports that a `WorkerHost` transfers. Install it while the worker's module runs. */
export class WorkerBootstrap {
  /** Takes the first bootstrap message. */
  static accept<T>(target: MessageTarget, setup: ScopeSetup<T>): Promise<WorkerScope<T>> {
    return new Promise((resolve, reject) => {
      WorkerBootstrap.#subscribe(target, (event, stop) => {
        try {
          const ports = BootstrapPorts.parse(event);

          if (ports === undefined) return;
          resolve(
            WorkerScope.start(ports, (bootstrapPorts) => {
              stop();

              return setup(bootstrapPorts);
            })
          );
        } catch (error) {
          new Cleanup().run(stop);
          reject(error);
        }
      });
    });
  }

  /** Takes every bootstrap message until the returned function is called. Earlier scopes remain. */
  static listen<T>(target: MessageTarget, { setup, handleScope, handleError }: ListenOptions<T>): () => void {
    return WorkerBootstrap.#subscribe(target, (event) => {
      let scope: WorkerScope<T> | undefined;

      try {
        const ports = BootstrapPorts.parse(event);

        if (ports === undefined) return;
        scope = WorkerScope.start(ports, setup);
        handleScope?.(scope);
      } catch (error) {
        new Cleanup().run(() => scope?.dispose());
        if (handleError === undefined) throw error;
        handleError(error);
      }
    });
  }

  static #subscribe(target: MessageTarget, receive: (event: MessageEventLike, stop: () => void) => void): () => void {
    const release = PortOwnership.acquire(target);
    let isActive = true;
    const listener: MessageListener = (event) => {
      if (!isActive) return;
      receive(event, stop);
    };

    const stop = (): void => {
      if (!isActive) return;
      isActive = false;
      try {
        target.removeEventListener('message', listener);
      } finally {
        release();
      }
    };

    try {
      target.addEventListener('message', listener);
      if (isActive) target.start?.();
    } catch (error) {
      new Cleanup().run(stop);
      throw error;
    }

    return stop;
  }
}
