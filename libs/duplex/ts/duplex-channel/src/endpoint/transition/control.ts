import type { FrameKind } from '@typeport/duplex-core/wire';
import type { AckControl, ListenControl, OpenControl, RefuseControl } from '@typeport/duplex-transport/endpoint';
import type { AckScope, OpeningScope, SessionScope } from './scope.js';

export type { AckControl, ListenControl, OpenControl, RefuseControl };

export type HandshakeControl = ListenControl | OpenControl | AckControl | RefuseControl;

/** A decoded control with the scope of the phase that received it. */
export type HandshakeInput =
  | { readonly kind: FrameKind.Listen; readonly control: ListenControl; readonly scope: OpeningScope }
  | { readonly kind: FrameKind.Open; readonly control: OpenControl; readonly scope: OpeningScope | SessionScope }
  | { readonly kind: FrameKind.Ack; readonly control: AckControl; readonly scope: AckScope }
  | { readonly kind: FrameKind.Refuse; readonly control: RefuseControl; readonly scope: OpeningScope };
