import { Role } from '@typeport/duplex-core';
import { vi } from 'vitest';

import { ProviderBatchPolicy } from '@typeport/duplex-provider-strategy-batch';
import { ChannelSettings, type AttemptScope, type FrameKind } from '../../../src/endpoint/index.js';
import { Channel } from '../../../src/index.js';
import { Calculation, CalculationPeer } from '@typeport/duplex-test-support/fixtures/calculator.provider';
import { CONNECTION, MemoryDriver, NO_CHECKS, settle } from '@typeport/duplex-test-support/harness/channel';
import { takeFrameKinds } from '../channel/frames.js';
import { RecordingRole, RoleFixture } from '../recording-role.js';
import { startTransport } from '@typeport/duplex-test-support/harness/transport';

class RecordingChannel extends Channel<typeof Calculation, CalculationPeer.Calculator> {
  constructor(driver: MemoryDriver, role: RecordingRole) {
    const settings = new ChannelSettings(NO_CHECKS, undefined, 64, { validatesInput: true, enforcesTypeLimit: false });
    const policy = new ProviderBatchPolicy(Calculation, settings);

    super(startTransport(driver), Calculation, CalculationPeer.Calculator, role, settings, policy);
  }
}

export class AttemptFixture {
  readonly driver = new MemoryDriver();
  readonly role = new RecordingRole(Role.Provider);
  readonly channel = new RecordingChannel(this.driver, this.role);

  static async create(): Promise<AttemptFixture> {
    const fixture = new AttemptFixture();

    await settle();
    fixture.driver.take();

    return fixture;
  }

  begin(id: number): AttemptScope {
    return this.role.handshakeScopes.at(-1)!.beginAttempt(RoleFixture.createOpen(id))!;
  }

  /** Runs once, while the driver reports the capacity for the next write. */
  interruptCapacityCheck(interrupt: () => void): void {
    vi.spyOn(this.driver, 'getQueuedBytes').mockImplementationOnce(() => {
      interrupt();

      return 0;
    });
  }

  async takeFrameKinds(): Promise<FrameKind[]> {
    await settle();

    return takeFrameKinds(this.driver);
  }

  static install(attempt: AttemptScope, id: number, connection = CONNECTION): boolean {
    return attempt.tryInstall(RoleFixture.createAck(id, connection), RoleFixture.createSession(id));
  }
}
