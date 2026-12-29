import { FrameKind } from '@typeport/duplex-core/wire';

import type { MemoryDriver } from '@typeport/duplex-test-support/harness/channel';
import type { TestFrame } from '@typeport/duplex-test-support/harness/frames';

export function takeFrames(driver: MemoryDriver): TestFrame[] {
  return driver.take().flatMap((batch) => batch.frames);
}

export function takeFrameKinds(driver: MemoryDriver): FrameKind[] {
  return takeFrames(driver).map(({ kind }) => kind);
}

export function takeKinds(driver: MemoryDriver): string[] {
  return takeFrameKinds(driver).map((kind) => FrameKind[kind]);
}
