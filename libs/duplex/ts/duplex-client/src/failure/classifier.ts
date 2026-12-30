import { CORE, ErrorCode, type VersionNumber } from '@typeport/duplex-core';
import type { RefuseControl } from '@typeport/duplex-channel/endpoint';
import { VersionConflict } from './conflict.js';
import { VersionRefusal } from './refusal.js';
import { VersionSubject } from './subject.js';

export class VersionClassifier {
  /** Without a `Refuse`, only the core major of the provider is known: the minor is 0 and `providerMajors` is empty. */
  static classifyCore(coreMajor: number): VersionRefusal | undefined {
    if (coreMajor === 0 || coreMajor === CORE.major) return undefined;

    return VersionRefusal.create({
      provider: { major: coreMajor, minor: 0 },
      client: CORE,
      providerMajors: [],
      subject: VersionSubject.Core,
      conflict: coreMajor < CORE.major ? VersionConflict.OlderProvider : VersionConflict.NewerProvider
    });
  }

  static classify(refuse: RefuseControl, client: VersionNumber): VersionRefusal | undefined {
    const { reason, core, protocol, majors } = refuse;

    if (reason !== ErrorCode.VersionMismatch && reason !== ErrorCode.UnsupportedVersion) return undefined;

    const isCore = core.major !== CORE.major;
    const subject = isCore ? VersionSubject.Core : VersionSubject.Protocol;
    const providerVersion = isCore ? core : protocol;
    const clientVersion = isCore ? CORE : client;
    const acceptsClientMajor =
      providerVersion.major === clientVersion.major || (!isCore && majors.includes(clientVersion.major));
    let conflict: VersionConflict;

    if (reason === ErrorCode.UnsupportedVersion) conflict = VersionConflict.NewerProvider;
    else if (acceptsClientMajor) conflict = VersionConflict.DefinitionDifference;
    else if (providerVersion.major < clientVersion.major) conflict = VersionConflict.OlderProvider;
    else conflict = VersionConflict.NewerProvider;

    return VersionRefusal.create({
      provider: providerVersion,
      client: clientVersion,
      providerMajors: majors,
      subject,
      conflict
    });
  }
}
