export enum HandshakeValue {
  Open = 0,
  Ack = 1,
  Refusal = 2
}

export interface HandshakePayloadDescriptor<Open = unknown, Ack = unknown, Refusal = unknown> {
  readonly open: Open;
  readonly ack: Ack;
  readonly refusal: Refusal;
}

export interface IHandshake {
  readonly hasOpen: boolean;
  /** Declared for type inference only. Generated handshakes store no payload values. */
  readonly payloads?: HandshakePayloadDescriptor;
}
