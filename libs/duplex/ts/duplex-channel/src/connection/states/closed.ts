import type { ConnectionClosure } from '../state.js';

export class ClosedState {
  constructor(readonly state: ConnectionClosure) {}
}
