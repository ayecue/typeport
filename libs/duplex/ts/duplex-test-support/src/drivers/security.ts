import { Security, SecurityRole } from '@typeport/duplex-security';

export const USER_IDENTITY = new Uint8Array(32).fill(1);
export const CALCULATOR_IDENTITY = new Uint8Array(32).fill(2);
export const UNTRUSTED_IDENTITY = new Uint8Array(32).fill(9);

export function createClientNoise(signBatches = true): Security {
  return new Security({
    role: SecurityRole.Initiator,
    identity: USER_IDENTITY,
    verify: Security.createPinnedKeyVerifier([Security.derivePublicKey(CALCULATOR_IDENTITY)]),
    signBatches
  });
}

export function createUntrustedClientNoise(signBatches = true): Security {
  return new Security({
    role: SecurityRole.Initiator,
    identity: UNTRUSTED_IDENTITY,
    verify: Security.createPinnedKeyVerifier([Security.derivePublicKey(CALCULATOR_IDENTITY)]),
    signBatches
  });
}

export function createProviderNoise(signBatches = true): Security {
  return new Security({
    role: SecurityRole.Responder,
    identity: CALCULATOR_IDENTITY,
    verify: Security.createPinnedKeyVerifier([Security.derivePublicKey(USER_IDENTITY)]),
    signBatches
  });
}
