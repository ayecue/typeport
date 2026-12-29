import type { ConnectionInit } from '../state.js';
import type { HandshakeScope } from '../../endpoint/transition/input/handshake.js';

export class InitState {
  started = false;

  constructor(
    readonly state: ConnectionInit,
    readonly scope: HandshakeScope
  ) {}
}
