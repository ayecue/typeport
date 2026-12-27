import { ErrorCode } from '@typeport/duplex-core';
import { FrameKind, type RefuseControl } from '@typeport/duplex-channel/endpoint';

export function createRefuse(overrides: Partial<RefuseControl> = {}): RefuseControl {
  return {
    kind: FrameKind.Refuse,
    id: 11,
    reason: ErrorCode.VersionMismatch,
    core: { major: 1, minor: 0 },
    protocol: { major: 1, minor: 0 },
    majors: [1],
    payload: new Uint8Array(0),
    ...overrides
  };
}
