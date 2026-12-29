import type { Deprecation } from '@typeport/duplex-channel';
import type { VersionNumber } from '@typeport/duplex-core';
import type { AckControl, SessionDefinition } from '@typeport/duplex-channel/endpoint';
import type { MigrationCatalog } from '../migration/catalog.js';

export interface HandshakeCandidate {
  readonly id: number;
  readonly core: VersionNumber;
  readonly protocol: VersionNumber;
  readonly catalog: MigrationCatalog | undefined;
  readonly fingerprint: number;
  readonly deprecation: Deprecation | undefined;
}

/** An encoded Ack with the session it installs. */
export interface PreparedAck {
  readonly control: AckControl;
  readonly session: SessionDefinition;
}
