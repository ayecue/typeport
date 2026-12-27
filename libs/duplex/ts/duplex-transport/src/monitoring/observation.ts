import { ObservationFactory } from './factory.js';

/**
 * Integration contract for library collectors. Use the owner only as a weak key during setup.
 * Recorders must perform bounded local updates and never call application code or re-enter the runtime.
 */
export function defineObservation<S extends string, C>(scope: S, create: C): ObservationFactory<S, C> {
  return new ObservationFactory(scope, create);
}

export { ObservationFactory } from './factory.js';
export * from './events.js';
export type * from './transport.js';

export enum SampleState {
  Live,
  EndTransition,
  End,
  Detached
}
