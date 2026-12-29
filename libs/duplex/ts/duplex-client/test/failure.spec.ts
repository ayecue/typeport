import { CORE, ErrorCode } from '@typeport/duplex-core';
import { describe, expect, it } from 'vitest';

import { VersionConflict, VersionRefusal, VersionSubject } from '../src/index.js';
import { VersionClassifier } from '../src/failure/classifier.js';
import { createRefuse } from './support/refusal.js';

describe('VersionRefusal', () => {
  it('should copy provider majors and retain version references', () => {
    const majors = [1, 2];
    const provider = { major: 2, minor: 1 };
    const client = { major: 1, minor: 3 };
    const refusal = VersionRefusal.create({
      provider,
      client,
      providerMajors: majors,
      subject: VersionSubject.Protocol,
      conflict: VersionConflict.NewerProvider
    });

    majors.push(3);

    expect(refusal.providerMajors).toEqual([1, 2]);
    expect(refusal.provider).toBe(provider);
    expect(refusal.client).toBe(client);
  });

  it('should mark only older provider conflicts as provider updates', () => {
    const base = {
      provider: { major: 1, minor: 0 },
      client: { major: 1, minor: 0 },
      providerMajors: [1],
      subject: VersionSubject.Protocol
    };

    expect(VersionRefusal.create({ ...base, conflict: VersionConflict.OlderProvider }).isProviderUpdate).toBe(true);
    expect(VersionRefusal.create({ ...base, conflict: VersionConflict.NewerProvider }).isProviderUpdate).toBe(false);
    expect(VersionRefusal.create({ ...base, conflict: VersionConflict.DefinitionDifference }).isProviderUpdate).toBe(
      false
    );
  });

  it.each([
    [
      VersionSubject.Protocol,
      VersionConflict.DefinitionDifference,
      { major: 1, minor: 2 },
      { major: 1, minor: 2 },
      'The provider and the client are both at version 1.2 but their definitions differ; rebuild one of them.'
    ],
    [
      VersionSubject.Protocol,
      VersionConflict.DefinitionDifference,
      { major: 1, minor: 3 },
      { major: 1, minor: 2 },
      "The provider at version 1.3 accepts the client's version 1.2 but their definitions of it differ; rebuild one of them."
    ],
    [
      VersionSubject.Core,
      VersionConflict.DefinitionDifference,
      { major: 1, minor: 0 },
      { major: 1, minor: 0 },
      "The provider's duplex core and the client are both at version 1.0 but their definitions differ; rebuild one of them."
    ],
    [
      VersionSubject.Core,
      VersionConflict.DefinitionDifference,
      { major: 2, minor: 1 },
      { major: 1, minor: 0 },
      "The provider's duplex core at version 2.1 accepts the client's version 1.0 but their definitions of it differ; rebuild one of them."
    ],
    [
      VersionSubject.Protocol,
      VersionConflict.OlderProvider,
      { major: 1, minor: 0 },
      { major: 1, minor: 2 },
      'The provider is at version 1.0 which does not satisfy the client requirement of 1.2. Please update the provider.'
    ],
    [
      VersionSubject.Protocol,
      VersionConflict.NewerProvider,
      { major: 2, minor: 0 },
      { major: 1, minor: 2 },
      'The provider is at version 2.0 which does not satisfy the client requirement of 1.x. Please update the client.'
    ],
    [
      VersionSubject.Core,
      VersionConflict.NewerProvider,
      { major: 2, minor: 0 },
      { major: 1, minor: 0 },
      "The provider's duplex core is at version 2.0 which does not satisfy the client requirement of 1.x. Please update the client."
    ],
    [
      VersionSubject.Core,
      VersionConflict.OlderProvider,
      { major: 1, minor: 0 },
      { major: 1, minor: 1 },
      "The provider's duplex core is at version 1.0 which does not satisfy the client requirement of 1.1. Please update the provider."
    ]
  ] as const)(
    'should format the %s refusal for %s (provider %o, client %o)',
    (subject, conflict, provider, client, expectedMessage) => {
      const refusal = VersionRefusal.create({
        provider,
        client,
        providerMajors: [provider.major],
        subject,
        conflict
      });

      expect(refusal.toString()).toBe(expectedMessage);
      expect(String(refusal)).toBe(expectedMessage);
    }
  );
});

describe('VersionClassifier', () => {
  it.each([ErrorCode.Busy, ErrorCode.Denial, ErrorCode.ClosedChannel, ErrorCode.Timeout, ErrorCode.Insecure])(
    'should ignore non version refusal reason %s',
    (reason) => {
      expect(VersionClassifier.classify(createRefuse({ reason }), { major: 1, minor: 0 })).toBeUndefined();
    }
  );

  it('should classify unsupported version as newer provider even for lower majors', () => {
    const refusal = VersionClassifier.classify(
      createRefuse({
        reason: ErrorCode.UnsupportedVersion,
        protocol: { major: 0, minor: 5 },
        core: CORE,
        majors: [0]
      }),
      { major: 2, minor: 1 }
    );

    expect(refusal).toBeDefined();
    expect(refusal!.subject).toBe(VersionSubject.Protocol);
    expect(refusal!.conflict).toBe(VersionConflict.NewerProvider);
    expect(refusal!.isProviderUpdate).toBe(false);
    expect(refusal!.provider).toEqual({ major: 0, minor: 5 });
    expect(refusal!.client).toEqual({ major: 2, minor: 1 });
  });

  it('should classify core major mismatches against core version ignoring migration majors', () => {
    const client = { major: 1, minor: 5 };
    const newerCore = createRefuse({
      core: { major: CORE.major + 1, minor: 0 },
      protocol: { major: 1, minor: 0 },
      majors: [1, 2]
    });
    const newer = VersionClassifier.classify(newerCore, client);

    expect(newer).toBeDefined();
    expect(newer!.subject).toBe(VersionSubject.Core);
    expect(newer!.provider).toBe(newerCore.core);
    expect(newer!.client).toBe(CORE);
    expect(newer!.conflict).toBe(VersionConflict.NewerProvider);
    expect(newer!.providerMajors).toEqual([1, 2]);
    expect(newer!.providerMajors).not.toBe(newerCore.majors);

    const olderCore = createRefuse({ core: { major: 0, minor: 9 }, majors: [] });
    const older = VersionClassifier.classify(olderCore, client);

    expect(older!.subject).toBe(VersionSubject.Core);
    expect(older!.client).toBe(CORE);
    expect(older!.conflict).toBe(VersionConflict.OlderProvider);
    expect(older!.isProviderUpdate).toBe(true);
  });

  it('should classify protocol definition differences for equal or migrated client majors', () => {
    const client = { major: 1, minor: 2 };
    const sameMajor = VersionClassifier.classify(
      createRefuse({ protocol: { major: 1, minor: 0 }, majors: [] }),
      client
    );

    expect(sameMajor!.subject).toBe(VersionSubject.Protocol);
    expect(sameMajor!.conflict).toBe(VersionConflict.DefinitionDifference);
    expect(sameMajor!.client).toBe(client);
    expect(sameMajor!.provider).toEqual({ major: 1, minor: 0 });

    const majorOverlap = VersionClassifier.classify(
      createRefuse({ protocol: { major: 2, minor: 0 }, majors: [1, 2] }),
      client
    );

    expect(majorOverlap!.conflict).toBe(VersionConflict.DefinitionDifference);
    expect(majorOverlap!.providerMajors).toEqual([1, 2]);

    const migrationOverridesLowerMajor = VersionClassifier.classify(
      createRefuse({ protocol: { major: 0, minor: 5 }, majors: [1] }),
      client
    );

    expect(migrationOverridesLowerMajor!.conflict).toBe(VersionConflict.DefinitionDifference);
  });

  it('should classify unaccepted protocol majors as older or newer provider', () => {
    const client = { major: 2, minor: 1 };
    const older = VersionClassifier.classify(createRefuse({ protocol: { major: 1, minor: 4 }, majors: [1] }), client);

    expect(older!.conflict).toBe(VersionConflict.OlderProvider);
    expect(older!.isProviderUpdate).toBe(true);

    const newer = VersionClassifier.classify(createRefuse({ protocol: { major: 3, minor: 0 }, majors: [3] }), client);

    expect(newer!.conflict).toBe(VersionConflict.NewerProvider);
    expect(newer!.isProviderUpdate).toBe(false);
  });
});
