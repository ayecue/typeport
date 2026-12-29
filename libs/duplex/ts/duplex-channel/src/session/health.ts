import { ErrorCode, type HealthCheck } from '@typeport/duplex-core';
import { FrameKind } from '@typeport/duplex-core/wire';
import type { ConnectionListener } from '../connection/state.js';
import type { ActiveState } from '../connection/states/active.js';
import type { ConnectionRole } from '../endpoint/policy.js';

export enum Health {
  Healthy,
  Unhealthy
}

export class SessionHealth {
  #missedChecks = 0;
  #activitySinceCheck = false;

  getStatus(healthCheck: HealthCheck | undefined): Health {
    if (healthCheck === undefined) return Health.Healthy;

    return this.#missedChecks > healthCheck.unhealthyThreshold ? Health.Unhealthy : Health.Healthy;
  }

  /** Returns whether activity cleared any missed checks. */
  recordActivity(): boolean {
    const hadMissedChecks = this.#missedChecks !== 0;

    this.#missedChecks = 0;
    this.#activitySinceCheck = true;

    return hadMissedChecks;
  }

  runCheck(
    healthCheck: HealthCheck | undefined,
    phase: ActiveState,
    listener: ConnectionListener,
    role: ConnectionRole
  ): void {
    if (healthCheck === undefined) return;
    if (this.#activitySinceCheck) {
      this.#activitySinceCheck = false;

      return;
    }

    this.#missedChecks++;
    if (this.#missedChecks <= healthCheck.closeThreshold) {
      listener.handleControlOut({ kind: FrameKind.Ping }, phase.state.id);

      return;
    }

    role.handleSessionEnd(phase.scope, ErrorCode.Timeout, true);
  }
}
