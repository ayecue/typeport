import { Role } from '@typeport/duplex-core';
import { Transport } from '@typeport/duplex-transport';
import { vi } from 'vitest';

import { CHANNEL, CONNECTION, logFrame, MemoryDriver } from '../../../duplex-channel/test/support/channel.js';
import { encodeFrame, encodeSlices, TestAliasTable } from '../../../duplex-channel/test/support/frames.js';
import { Relay } from '../../src/index.js';

export function attachSiblings() {
  const driver = new MemoryDriver();
  const owner = Transport.prepare(driver);
  const pause = vi.spyOn(driver, 'pause');
  const resume = vi.spyOn(driver, 'resume');
  const siblings = [CHANNEL, CHANNEL + 1].map((channel) => {
    const relay = Relay.attach(owner.transport, channel, Role.Provider);
    const events: unknown[] = [];
    const createSlice = (from: Role, text: string) => ({
      channel,
      from,
      connection: CONNECTION,
      frames: [logFrame(text)]
    });

    relay.port.onmessage = ({ data }) =>
      events.push(data instanceof Uint8Array ? new TestAliasTable().read(data) : data);

    return { channel, relay, events, createSlice };
  });

  const deliver = (...slices: [index: number, text: string][]) =>
    driver.dispatch(
      encodeSlices(
        slices.map(([index, text]) => ({
          route: { from: Role.Client, channel: siblings[index]!.channel, connection: CONNECTION },
          bytes: encodeFrame(logFrame(text))
        }))
      )
    );

  const dispose = () => {
    owner.dispose();
    for (const { relay } of siblings) relay.port.close();
  };

  owner.start();

  return { driver, owner, pause, resume, siblings, deliver, dispose };
}
