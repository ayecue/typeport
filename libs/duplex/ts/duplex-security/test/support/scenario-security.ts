import { Role } from '@typeport/duplex-core';

import type { SecuredEnd } from '@typeport/duplex-test-support/harness/scenario';
import { Security, SecurityRole } from '../../src/index.js';
import { fillZeros } from '@typeport/duplex-test-support/harness/security';

function createKey(byte: number): Uint8Array {
  return new Uint8Array(32).fill(byte);
}

export function buildScenarioSecurity(role: Role, { identity, trusts, signsBatches }: SecuredEnd): Security {
  return new Security({
    role: role === Role.Client ? SecurityRole.Initiator : SecurityRole.Responder,
    identity: identity === undefined ? undefined : createKey(identity),
    verify:
      trusts === undefined
        ? undefined
        : Security.createPinnedKeyVerifier(trusts.map((trustedKey) => Security.derivePublicKey(createKey(trustedKey)))),
    signBatches: signsBatches === true,
    fillRandomBytes: fillZeros
  });
}
