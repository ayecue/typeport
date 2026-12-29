import type { VersionNumber } from '@typeport/duplex-core';
import { VersionConflict } from './conflict.js';
import type { VersionRefusalDetail } from './detail.js';
import { VersionSubject } from './subject.js';

export class VersionRefusal {
  private constructor(
    readonly provider: VersionNumber,
    readonly client: VersionNumber,
    /** Its own major and the majors it migrates. */
    readonly providerMajors: readonly number[],
    readonly subject: VersionSubject,
    readonly conflict: VersionConflict
  ) {}

  static create({ provider, client, providerMajors, subject, conflict }: VersionRefusalDetail): VersionRefusal {
    return new VersionRefusal(provider, client, [...providerMajors], subject, conflict);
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
