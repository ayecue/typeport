import { CORE, ErrorCode } from '@typeport/duplex-core';
import { VersionNumber, VersionTable, type OpenControl } from '@typeport/duplex-channel/endpoint';
import { MigrationCatalog } from '../migration/catalog.js';
import type { MigrationPath } from '../migration/path.js';
import type { MigrationTable } from '../migration/table.js';
import type { HandshakeCandidate } from './candidate.js';

export interface HandshakeCompatibility {
  readonly flavour: VersionTable;
  readonly path: MigrationPath | undefined;
  readonly refusalReason: ErrorCode | undefined;
}

/** Decides which versions the peers can use together. */
export class Negotiation {
  readonly #flavour: VersionTable;
  readonly #migrations: MigrationTable;

  constructor(flavour: VersionTable, migrations: MigrationTable) {
    this.#flavour = flavour;
    this.#migrations = migrations;
  }

  resolveVersions(open: OpenControl): HandshakeCompatibility {
    const nativeMajor = this.#flavour.version.major;

    if (open.protocol.major === nativeMajor) return Negotiation.#checkVersions(open, this.#flavour, undefined);

    const path = this.#migrations.findPath(open.protocol.major, nativeMajor);

    if (path === undefined) return { flavour: this.#flavour, path, refusalReason: ErrorCode.VersionMismatch };

    const { version, versions } = path.oldestProtocol;

    return Negotiation.#checkVersions(open, new VersionTable(version, versions), path);
  }

  createCandidate(open: OpenControl, { flavour, path }: HandshakeCompatibility): HandshakeCandidate {
    const note = flavour.getVersionInfo(open.protocol.minor)?.deprecationNote;
    const protocol = VersionNumber.selectLowerMinor(open.protocol, flavour.version);

    return {
      id: open.id,
      core: VersionNumber.selectLowerMinor(CORE, open.core),
      protocol,
      catalog:
        path === undefined
          ? undefined
          : new MigrationCatalog(
              path.oldestProtocol,
              path.instantiate({ olderVersion: protocol, nativeVersion: this.#flavour.version })
            ),
      fingerprint: flavour.getFingerprint(protocol.minor) ?? 0,
      deprecation: note === undefined ? undefined : { version: open.protocol, note }
    };
  }

  static #checkVersions(
    open: OpenControl,
    flavour: VersionTable,
    path: MigrationPath | undefined
  ): HandshakeCompatibility {
    return { flavour, path, refusalReason: Negotiation.#findRefusalReason(open, flavour) };
  }

  static #findRefusalReason(open: OpenControl, flavour: VersionTable): ErrorCode | undefined {
    if (open.core.major !== CORE.major) return ErrorCode.VersionMismatch;
    if (
      open.protocol.minor <= flavour.version.minor &&
      flavour.getFingerprint(open.protocol.minor) !== open.fingerprint
    )
      return ErrorCode.VersionMismatch;
    if (flavour.getVersionInfo(open.protocol.minor)?.unsupported === true) return ErrorCode.UnsupportedVersion;

    return undefined;
  }
}
