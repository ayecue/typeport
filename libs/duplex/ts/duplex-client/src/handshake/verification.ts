import { CORE } from '@typeport/duplex-core';
import { VersionNumber, type AckControl, type VersionTable } from '@typeport/duplex-channel/endpoint';

export class AckVerifier {
  static isCompatible(ack: AckControl, flavour: VersionTable): boolean {
    return (
      VersionNumber.isWithin(ack.core, CORE) &&
      VersionNumber.isWithin(ack.protocol, flavour.version) &&
      flavour.getFingerprint(ack.protocol.minor) === ack.fingerprint
    );
  }
}
