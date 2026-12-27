import { FrameKind } from '@typeport/duplex-core/wire';
import { Role } from '@typeport/duplex-core';
import { ObserverChannel, Tracking } from '@typeport/duplex-test-support/fixtures/tracking.client';
import {
  TrackerChannel,
  TrackerRouter,
  type Event,
  type Echo,
  type Position
} from '@typeport/duplex-test-support/fixtures/tracking.provider';
import { ack, createMemoryTransport, type MemoryDriver, NO_CHECKS, NO_CONNECTION, open, settle } from './channel.js';
import { encode, type TestFrame } from './frames.js';

export class Tracker extends TrackerRouter {
  readonly updates: string[] = [];

  override handlePosition(message: Position): void {
    this.updates.push(message.text);
  }

  override handleEvent(message: Event): void {
    this.updates.push(message.text);
  }

  override handleEcho(message: Echo): number {
    return message.value;
  }
}

export function deliverTracking(
  driver: MemoryDriver,
  from: Role,
  connection: number,
  frame: TestFrame,
  minor: number = Tracking.version.minor
): void {
  if (frame.kind === FrameKind.Open || frame.kind === FrameKind.Ack) {
    frame = { ...frame, protocol: { ...Tracking.version, minor }, fingerprint: Tracking.versions[minor]!.fingerprint };
  }

  driver.dispatch(encode({ channel: Tracking.channelId, from, connection, frames: [frame] }));
}

export async function createObserver() {
  const { driver, transport, scheduler } = createMemoryTransport();
  const observer = new ObserverChannel(transport, NO_CHECKS);

  deliverTracking(driver, Role.Provider, NO_CONNECTION, ack());
  await settle();
  driver.take();

  return { driver, transport, scheduler, observer };
}

export async function createTracker(minor?: number) {
  const { driver, transport, scheduler } = createMemoryTransport();
  const tracker = new TrackerChannel(transport, NO_CHECKS);

  deliverTracking(driver, Role.Client, NO_CONNECTION, open(), minor);
  await settle();
  driver.take();

  return { driver, transport, scheduler, tracker };
}
