import { FrameKind } from '@typeport/duplex-core/wire';

import type { MemoryDriver } from '../channel.js';
import type { TestFrame } from '../frames.js';

export function takeFrames(driver: MemoryDriver): TestFrame[] {
  return driver.take().flatMap((batch) => batch.frames);
}

export function takeFrameKinds(driver: MemoryDriver): FrameKind[] {
  return takeFrames(driver).map(({ kind }) => kind);
}

export function takeKinds(driver: MemoryDriver): string[] {
  return takeFrameKinds(driver).map((kind) => FrameKind[kind]);
}
