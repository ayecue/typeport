import { once } from 'node:events';
import { createConnection, createServer, type AddressInfo, type Socket } from 'node:net';

import { Downstream, HttpDriver } from '@typeport/duplex-client-driver-http';
import { ClientStreamDriver } from '@typeport/duplex-client-driver-stream';
import { WebSocketConnector } from '@typeport/duplex-client-driver-websocket';
import { ClientWorkerDriver } from '@typeport/duplex-client-driver-worker';
import { HttpServer } from '@typeport/duplex-provider-driver-http';
import { ProviderStreamDriver } from '@typeport/duplex-provider-driver-stream';
import { WebSocketListener } from '@typeport/duplex-provider-driver-websocket';
import { ProviderWorkerDriver } from '@typeport/duplex-provider-driver-worker';
import { Transport, type PreparedTransport } from '@typeport/duplex-transport';
import { onTestFinished } from 'vitest';

import { client, provider } from './calculator.mjs';
import { Adder } from './routers.mjs';

const OPTIONS = { healthCheck: false } as const;
const WEBSOCKET_LIMITS = { maxPayload: 1 << 20, maxPendingBytes: 16 << 20 } as const;

function serveCalculator(transport: Transport): provider.CalculatorChannel {
  return new provider.CalculatorChannel(transport, { ...OPTIONS, routers: [new Adder()] });
}

async function connectUser(owner: PreparedTransport, startPeer?: () => void): Promise<client.UserChannel> {
  const user = new client.UserChannel(owner.transport, OPTIONS);

  onTestFinished(() => owner.dispose());
  await new Promise<void>((resolve) => {
    user.subscribeAck(() => resolve());
    startPeer?.();
    owner.start();
  });

  return user;
}

export async function connectTcp() {
  const server = createServer();

  server.listen(0, '127.0.0.1');
  await once(server, 'listening');

  const connection = once(server, 'connection');
  const providerSocket = createConnection((server.address() as AddressInfo).port, '127.0.0.1');
  const [clientSocket] = (await connection) as [Socket];

  onTestFinished(() => {
    providerSocket.destroy();
    clientSocket.destroy();
    server.close();
  });

  const service = ProviderStreamDriver.adoptTcp(providerSocket);
  const calculator = serveCalculator(service.transport);
  const user = await connectUser(ClientStreamDriver.adoptTcp(clientSocket), () => service.start());

  return { user, calculator };
}

export async function connectPort() {
  const { port1, port2 } = new MessageChannel();

  onTestFinished(() => {
    port1.close();
    port2.close();
  });

  const service = ProviderWorkerDriver.adopt(port1);
  const calculator = serveCalculator(service.transport);
  const user = await connectUser(ClientWorkerDriver.adopt(port2), () => service.start());

  return { user, calculator };
}

export async function connectWebSocket(): Promise<client.UserChannel> {
  const listener = new WebSocketListener({
    ...WEBSOCKET_LIMITS,
    path: '/duplex',
    origin: '*',
    maxConnections: 1,
    configure(transport) {
      serveCalculator(transport);

      return { dispose() {} };
    }
  });

  onTestFinished(() => listener.dispose());

  const { port } = await listener.listen(0, '127.0.0.1');

  return connectUser(WebSocketConnector.connect({ ...WEBSOCKET_LIMITS, url: `ws://127.0.0.1:${port}/duplex` }));
}

export async function connectHttp(downstream: Downstream = Downstream.Stream): Promise<client.UserChannel> {
  const server = await HttpServer.listen({
    downstream,
    configure(transport) {
      serveCalculator(transport);
    }
  });

  onTestFinished(() => server.close());

  const url = `http://127.0.0.1:${server.address.port}/duplex`;

  return connectUser(Transport.prepare(new HttpDriver({ url, downstream })));
}
