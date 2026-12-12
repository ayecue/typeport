import { ErrorCode } from '../../definition.generated.js';
import { CORE, type VersionNumber } from '../../protocol/index.js';

export enum VersionConflict {
  OlderProvider = 'olderProvider',
  /** Also when the provider no longer supports the client's version. */
  NewerProvider = 'newerProvider',
  /** The provider accepts the client's version but defines it differently, as unreleased builds do. */
  DefinitionDifference = 'definitionDifference'
}

export enum VersionSubject {
  Protocol = 'protocol',
  Core = 'core'
}

export class VersionRefusal {
  private constructor(
    readonly provider: VersionNumber,
    readonly client: VersionNumber,
    /** Its own major and the majors it migrates. */
    readonly providerMajors: readonly number[],
    readonly subject: VersionSubject,
    readonly conflict: VersionConflict
  ) {}

  static create(
    reason: ErrorCode,
    providerCore: VersionNumber,
    provider: VersionNumber,
    providerMajors: readonly number[],
    client: VersionNumber
  ): VersionRefusal | undefined {
    if (reason !== ErrorCode.VersionMismatch && reason !== ErrorCode.UnsupportedVersion) return undefined;

    const isCore = providerCore.major !== CORE.major;
    const subject = isCore ? VersionSubject.Core : VersionSubject.Protocol;
    const providerVersion = isCore ? providerCore : provider;
    const clientVersion = isCore ? CORE : client;
    const acceptsClientMajor =
      providerVersion.major === clientVersion.major || (!isCore && providerMajors.includes(clientVersion.major));
    let conflict: VersionConflict;

    if (reason === ErrorCode.UnsupportedVersion) conflict = VersionConflict.NewerProvider;
    else if (acceptsClientMajor) conflict = VersionConflict.DefinitionDifference;
    else if (providerVersion.major < clientVersion.major) conflict = VersionConflict.OlderProvider;
    else conflict = VersionConflict.NewerProvider;

    return new VersionRefusal(providerVersion, clientVersion, [...providerMajors], subject, conflict);
  }

  get isProviderUpdate(): boolean {
    return this.conflict === VersionConflict.OlderProvider;
  }

  toString(): string {
    const { provider, client } = this;
    const core = this.subject === VersionSubject.Core ? "'s duplex core" : '';
    const providerVersion = `${provider.major}.${provider.minor}`;

    if (this.conflict === VersionConflict.DefinitionDifference) {
      const clientVersion = `${client.major}.${client.minor}`;

      return clientVersion === providerVersion
        ? `The provider${core} and the client are both at version ${providerVersion} but their definitions differ; rebuild one of them.`
        : `The provider${core} at version ${providerVersion} accepts the client's version ${clientVersion} but their definitions of it differ; rebuild one of them.`;
    }

    const requirement = provider.major === client.major ? `${client.major}.${client.minor}` : `${client.major}.x`;

    return `The provider${core} is at version ${providerVersion} which does not satisfy the client requirement of ${requirement}. Please update the ${this.isProviderUpdate ? 'provider' : 'client'}.`;
  }
}
