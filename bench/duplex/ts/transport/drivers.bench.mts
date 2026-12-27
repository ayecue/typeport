import { test } from 'vitest';

import { client } from '../support/calculator.mjs';
import { connectHttp, connectPort, connectTcp, connectWebSocket } from '../support/connections.mjs';
import { createConnectedPair } from '../support/link.mjs';
import { Adder } from '../support/routers.mjs';

const ADD = new client.Add({ a: 1n, b: 2n });

test.for([1, 128])('should respond to %i concurrent requests over each driver', async (count, { bench }) => {
  const { user: memory } = await createConnectedPair(new Adder());
  const { user: port } = await connectPort();
  const { user: tcp } = await connectTcp();
  const webSocket = await connectWebSocket();
  const http = await connectHttp();
  const send = async (user: client.UserChannel) => {
    const sums = await Promise.all(Array.from({ length: count }, () => user.send(ADD)));

    if (!sums.every((sum) => sum === 3n)) throw new Error('incorrect sum');
  };

  await bench.compare(
    bench('memory', async () => send(memory)),
    bench('message port', async () => send(port)),
    bench('TCP', async () => send(tcp)),
    bench('WebSocket', async () => send(webSocket)),
    bench('HTTP stream', async () => send(http))
  );
});
