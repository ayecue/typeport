import type { ErrorCode, VersionNumber } from '@typeport/duplex-core';
import type { FrameKind } from '@typeport/duplex-core/wire';

export type Control =
  | {
      kind: FrameKind.Listen;
      /** The core major in the batch header, if it differs from `CORE.major`. */
      coreMajor?: number;
    }
  | {
      kind: FrameKind.Open;
      id: number;
      core: VersionNumber;
      protocol: VersionNumber;
      fingerprint: number;
      payload: Uint8Array;
    }
  | {
      kind: FrameKind.Ack;
      id: number;
      connection: number;
      core: VersionNumber;
      protocol: VersionNumber;
      fingerprint: number;
      deprecation: string | null;
      payload: Uint8Array;
    }
  | {
      kind: FrameKind.Refuse;
      id: number;
      reason: ErrorCode;
      core: VersionNumber;
      protocol: VersionNumber;
      majors: number[];
      payload: Uint8Array;
    }
  | { kind: FrameKind.Ping }
  | { kind: FrameKind.Pong }
  | { kind: FrameKind.Close; reason: ErrorCode };

export type ListenControl = Extract<Control, { kind: FrameKind.Listen }>;
export type OpenControl = Extract<Control, { kind: FrameKind.Open }>;
export type AckControl = Extract<Control, { kind: FrameKind.Ack }>;
export type RefuseControl = Extract<Control, { kind: FrameKind.Refuse }>;
export type CloseControl = Extract<Control, { kind: FrameKind.Close }>;
