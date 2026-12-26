import { SessionHealth } from '../../session/health.js';
import type { Session } from '../../session/identity.js';
import { ConnectionStateKind, type ActiveRoute, type ConnectionActive } from '../state.js';
import type { SessionScope } from '../../endpoint/transition/session.js';

export class ActiveState {
  readonly state: ConnectionActive;
  readonly route: ActiveRoute;
  readonly scope: SessionScope;
  readonly health = new SessionHealth();

  constructor(connection: number, session: Session, scope: SessionScope) {
    const { openId, ack, deprecation } = scope.session;

    this.state = Object.freeze({
      kind: ConnectionStateKind.Active,
      id: connection,
      openId,
      version: session.protocol,
      ack,
      deprecation,
      reason: undefined
    });
    this.route = { connection, session };
    this.scope = scope;
  }
}
