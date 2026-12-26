import { CORE, type ErrorCode, type VersionNumber } from '@typeport/duplex-core';
import { FrameKind, NO_BYTES, type RefuseControl } from '@typeport/duplex-channel/endpoint';

/** Creates refusals that tell the client which versions the provider accepts. */
export class RefusalFactory {
  readonly #version: VersionNumber;
  readonly #majors: readonly number[];

  constructor(version: VersionNumber, majors: readonly number[]) {
    this.#version = version;
    this.#majors = majors;
  }

  createRefuse(id: number, reason: ErrorCode, payload: Uint8Array = NO_BYTES): RefuseControl {
    return {
      kind: FrameKind.Refuse,
      id,
      reason,
      core: CORE,
      protocol: this.#version,
      majors: [...this.#majors],
      payload
    };
  }
}
