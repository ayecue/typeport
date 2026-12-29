import { once } from 'node:events';
import { setTimeout as delay } from 'node:timers/promises';

import { createConfirm } from '../../support/routers.mjs';
import { Encryption } from '../encryption.mjs';
import { ConfirmClient, StreamClient } from './clients.mjs';
import type { Workload, WORKLOAD_NAMES } from './process.mjs';

const LARGE_BYTES = 4 << 20;
const PACE = 40;
const RECONNECT_DELAY = 10;
const BUSY_CLIENT_COUNT = 40;

const port = Number(process.argv[2]);
const workload = process.argv[3] as (typeof WORKLOAD_NAMES)[Workload];
const encryption = Encryption.readEnvironment();
let isStopped = false;

const stop = once(process, 'message').then(() => {
  isStopped = true;
});

async function sendLarge(character: string, interval?: number): Promise<void> {
  const client = await ConfirmClient.connect(port, encryption, createConfirm(LARGE_BYTES, character));

  process.send!('ready');

  const start = performance.now();

  while (!isStopped) {
    await client.exchange();
    if (interval === undefined) continue;
    // Skip missed intervals so a stall never creates a burst.
    await delay(interval - ((performance.now() - start) % interval));
  }

  await client.close();
}

async function sendSmall(): Promise<void> {
  const clients = await Promise.all(
    Array.from({ length: BUSY_CLIENT_COUNT }, () => ConfirmClient.connect(port, encryption, createConfirm(32)))
  );

  process.send!('ready');
  await Promise.all(
    clients.map(async (client) => {
      while (!isStopped) await client.exchange();
      await client.close();
    })
  );
}

async function pause(): Promise<void> {
  const client = await ConfirmClient.connect(port, encryption, createConfirm(32));
  const resume = client.pause();

  process.send!('ready');
  await stop;
  await resume();
  await client.close();
}

async function reconnect(): Promise<void> {
  process.send!('ready');

  while (!isStopped) {
    const client = await ConfirmClient.connect(port, encryption, createConfirm(32));

    await client.close();
    await delay(RECONNECT_DELAY);
  }
}

async function readSlowly(): Promise<void> {
  const options = { streamWindow: 16, pauses: true };
  const clients = await Promise.all([1, 2].map(() => StreamClient.connect(port, encryption, options)));

  process.send!('ready');
  await Promise.all(
    clients.map(async (client) => {
      while (!isStopped) await client.exchange();
      await client.close();
    })
  );
}

const workloads: Record<(typeof WORKLOAD_NAMES)[Workload], () => Promise<void>> = {
  busy: sendSmall,
  large: () => sendLarge('x'),
  paced: () => sendLarge('x', PACE),
  'paced multibyte': () => sendLarge('é', PACE),
  paused: pause,
  reconnecting: reconnect,
  slow: readSlowly
};

await workloads[workload]();
process.disconnect!();
