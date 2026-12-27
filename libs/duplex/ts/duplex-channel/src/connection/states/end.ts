import type { ConnectionClosure } from '../state.js';

export class EndState {
  constructor(readonly state: ConnectionClosure) {}
}
