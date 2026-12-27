import type { RecordSecurity, SecurityFactory } from '@typeport/duplex-transport';
import { SecurityLevel } from '@typeport/duplex-core';

import { TAG_LENGTH } from './crypto/node.js';
import { CryptoProvider } from './crypto/provider.js';
import { SIGNATURE_LENGTH } from './handshake/exchange.js';
import type { SecurityOptions } from './handshake/options.js';
import { SecureSession } from './session.js';

export class Security implements SecurityFactory {
  readonly options: SecurityOptions;

  constructor(options: SecurityOptions) {
    this.options = options;
  }

  static createPinnedKeyVerifier(keys: readonly Uint8Array[]): (publicKey: Uint8Array) => boolean {
    return (publicKey) =>
      keys.some((key) => key.length === publicKey.length && key.every((byte, index) => byte === publicKey[index]));
  }

  static derivePublicKey(secret: Uint8Array): Uint8Array {
    return CryptoProvider.resolve().deriveIdentityKey(secret);
  }

  get level(): SecurityLevel {
    return this.options.verify === undefined ? SecurityLevel.Encrypted : SecurityLevel.Authenticated;
  }

  get signsBatches(): boolean {
    return this.options.signBatches === true;
  }

  get batchOverhead(): number {
    return TAG_LENGTH + (this.signsBatches ? SIGNATURE_LENGTH : 0);
  }

  createSession(): RecordSecurity {
    return new SecureSession(this.options);
  }
}
