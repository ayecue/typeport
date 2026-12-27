import type { Deprecation } from '@typeport/duplex-channel';
import type { VersionNumber } from '@typeport/duplex-core';
import type { AckControl, MessageCatalog, SessionDefinition } from '@typeport/duplex-channel/endpoint';

export interface HandshakeCandidate {
  readonly id: number;
  readonly core: VersionNumber;
  readonly protocol: VersionNumber;
  readonly catalog: MessageCatalog | undefined;
  readonly fingerprint: number;
  readonly deprecation: Deprecation | undefined;
}

/** An encoded Ack with the session it installs. */
export interface PreparedAck {
  readonly control: AckControl;
  readonly session: SessionDefinition;
}
