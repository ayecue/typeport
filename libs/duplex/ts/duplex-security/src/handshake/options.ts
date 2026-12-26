export enum SecurityRole {
  Initiator,
  Responder
}

export interface SecurityOptions {
  readonly role: SecurityRole;
  readonly identity?: Uint8Array;
  readonly verify?: (publicKey: Uint8Array) => boolean;
  readonly signBatches?: boolean;
  readonly fillRandomBytes?: (bytes: Uint8Array<ArrayBuffer>) => void;
}
