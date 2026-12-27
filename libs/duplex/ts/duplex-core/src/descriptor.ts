import type { Tag } from '@typeport/typedef-core';
import type { HandshakePayloadDescriptor, IHandshake } from './protocol/handshake.js';
import type { Exchange } from './protocol/exchange.js';
import type { TransportFlavour } from './protocol/flavour.js';
import type { IMessage, Message } from './protocol/message.js';
import type { VersionInfo, VersionNumber } from './protocol/version.js';

export enum SecurityLevel {
  Encrypted,
  Authenticated
}

export interface Protocol {
  readonly channel: string;
  readonly channelId: number;
  readonly version: VersionNumber;
  readonly core: VersionNumber;
  readonly versions: readonly VersionInfo[];
  readonly peers: readonly [number, number];
  readonly messages: readonly [readonly IMessage[], readonly IMessage[]];
  readonly handshake?: IHandshake;
  readonly flavours?: Readonly<Record<string, TransportFlavour>>;
  readonly security?: SecurityLevel;
  readonly signed?: boolean;
  readonly requiredCapabilities?: number;

  readonly tags?: readonly Tag[];
}

export type PeerOf<P extends Protocol> = P['peers'][number];
export type RemoteOf<P extends Protocol, L extends PeerOf<P>> = Exclude<PeerOf<P>, L>;
export type MessageOf<P extends Protocol> = InstanceType<P['messages'][number][number]>;
export type Inbound<P extends Protocol, L extends PeerOf<P>> = Extract<
  MessageOf<P>,
  Message<RemoteOf<P, L>, object, Exchange>
>;

type PayloadsOf<P extends Protocol> = P['handshake'] extends IHandshake
  ? NonNullable<P['handshake']['payloads']>
  : HandshakePayloadDescriptor<undefined, undefined, undefined>;

export type OpenOf<P extends Protocol> = PayloadsOf<P>['open'];
export type AckOf<P extends Protocol> = PayloadsOf<P>['ack'];
export type RefusalOf<P extends Protocol> = PayloadsOf<P>['refusal'];
