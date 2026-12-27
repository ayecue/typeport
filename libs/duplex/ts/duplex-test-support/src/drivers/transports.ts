import { once } from 'node:events';
import { readFileSync } from 'node:fs';
import { createConnection, createServer, type AddressInfo, type Socket } from 'node:net';
import { join } from 'node:path';
import { connect as connectTls, createServer as createTlsServer } from 'node:tls';

import { HttpDriver, Downstream } from '@typeport/duplex-client-driver-http';
import { ClientStreamDriver } from '@typeport/duplex-client-driver-stream';
import { WebSocketConnector } from '@typeport/duplex-client-driver-websocket';
import { ClientProcess } from '@typeport/duplex-client-driver-worker/process';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { HttpServer } from '@typeport/duplex-provider-driver-http';
import { ProviderStreamDriver } from '@typeport/duplex-provider-driver-stream';
import { WebSocketListener } from '@typeport/duplex-provider-driver-websocket';
import { ProviderProcess } from '@typeport/duplex-provider-driver-worker/process';
import { Relay } from '@typeport/duplex-relay';
import { Transport, type PreparedTransport } from '@typeport/duplex-transport';

import type * as calcClient from '../fixtures/calculator.client.generated.js';
import { Calculation } from '../fixtures/calculator.provider.generated.js';
import { Login } from '../fixtures/login.provider.generated.js';
import { Tracking } from '../fixtures/tracking.provider.generated.js';
import { Vault } from '../fixtures/vault.provider.generated.js';
import {
  attachAllProviders,
  attachCalculatorClient,
  attachCalculatorV2Provider,
  ConfirmationPolicy
} from './calculator.js';
import { createClientNoise, createProviderNoise, createUntrustedClientNoise } from './security.js';

const WEBSOCKET_LIMITS = { maxPayload: 1 << 20, maxPendingBytes: 16 << 20 } as const;

export interface SecurityPreset {
  readonly secure?: boolean;
  readonly signBatches?: boolean;
  readonly untrusted?: boolean;
  readonly tlsDir?: string;
}

function clientSecurity(options: SecurityPreset) {
  if (!options.secure) return undefined;

  return options.untrusted
    ? createUntrustedClientNoise(options.signBatches ?? true)
    : createClientNoise(options.signBatches ?? true);
}

export async function startTcpProvider(options: SecurityPreset = {}) {
  const onSocket = (socket: Socket) => {
    const security = options.secure ? createProviderNoise(options.signBatches ?? true) : undefined;
    const owner = ProviderStreamDriver.accept(socket, security ? { transport: { security } } : {});

    const bundle = attachAllProviders(owner.transport, options.secure ?? false);

    bundle.calculator.subscribeClose(() => owner.dispose());
    owner.start();
  };

  const server = options.tlsDir
    ? createTlsServer(
        {
          cert: readFileSync(join(options.tlsDir, 'cert.pem')),
          key: readFileSync(join(options.tlsDir, 'key.pem'))
        },
        onSocket
      )
    : createServer(onSocket);

  server.listen(0, '127.0.0.1');
  await once(server, 'listening');

  const { port } = server.address() as AddressInfo;

  return {
    port,
    close: () => new Promise<void>((resolve) => server.close(() => resolve()))
  };
}

export async function prepareTcpClient(port: number, options: SecurityPreset = {}): Promise<PreparedTransport> {
  let socket: Socket;

  if (options.tlsDir) {
    const tlsSocket = connectTls({
      port,
      host: '127.0.0.1',
      servername: 'localhost',
      ca: readFileSync(join(options.tlsDir, 'cert.pem'))
    });

    await once(tlsSocket, 'secureConnect');
    socket = tlsSocket;
  } else {
    socket = createConnection(port, '127.0.0.1');
    await once(socket, 'connect');
  }

  const security = clientSecurity(options);

  return ClientStreamDriver.adoptTcp(socket, {
    owned: true,
    ...(security ? { transport: { security } } : {})
  });
}

export async function connectTcpClient(
  port: number,
  policy: ConfirmationPolicy = new ConfirmationPolicy(),
  options: SecurityPreset = {}
): Promise<{ user: calcClient.UserChannel; owner: PreparedTransport }> {
  const owner = await prepareTcpClient(port, options);
  const user = attachCalculatorClient(owner.transport, policy);

  owner.start();

  return { user, owner };
}

export async function startHttpProvider(
  downstream: Downstream,
  options: SecurityPreset & { readonly allowOrigin?: string } = {}
) {
  const security = options.secure ? createProviderNoise(options.signBatches ?? true) : undefined;
  const server = await HttpServer.listen({
    downstream,
    ...(options.allowOrigin !== undefined ? { allowOrigin: options.allowOrigin } : {}),
    ...(security ? { transport: { security } } : {}),
    configure(transport) {
      attachAllProviders(transport, options.secure ?? false);
    }
  });

  return {
    url: `http://127.0.0.1:${server.address.port}/duplex`,
    close: () => server.close()
  };
}

export function prepareHttpClient(
  url: string,
  downstream: Downstream,
  options: SecurityPreset = {}
): PreparedTransport {
  const security = clientSecurity(options);

  return Transport.prepare(new HttpDriver({ url, downstream }), security ? { security } : {});
}

export function connectHttpClient(
  url: string,
  downstream: Downstream,
  policy: ConfirmationPolicy = new ConfirmationPolicy(),
  options: SecurityPreset = {}
): { user: calcClient.UserChannel; owner: PreparedTransport } {
  const owner = prepareHttpClient(url, downstream, options);
  const user = attachCalculatorClient(owner.transport, policy);

  owner.start();

  return { user, owner };
}

export async function startWebSocketProvider(options: SecurityPreset & { readonly origin?: string } = {}) {
  const security = options.secure ? createProviderNoise(options.signBatches ?? true) : undefined;
  const listener = new WebSocketListener({
    ...WEBSOCKET_LIMITS,
    path: '/duplex',
    origin: options.origin ?? '*',
    maxConnections: 16,
    ...(security ? { transport: { security } } : {}),
    configure(transport) {
      attachAllProviders(transport, options.secure ?? false);

      return { dispose() {} };
    }
  });
  const { port } = await listener.listen(0, '127.0.0.1');

  return {
    url: `ws://127.0.0.1:${port}/duplex`,
    close: () => listener.dispose()
  };
}

export function prepareWebSocketClient(url: string, options: SecurityPreset = {}): PreparedTransport {
  const security = clientSecurity(options);

  return WebSocketConnector.connect({
    ...WEBSOCKET_LIMITS,
    url,
    ...(security ? { transport: { security } } : {})
  });
}

export function connectWebSocketClient(
  url: string,
  policy: ConfirmationPolicy = new ConfirmationPolicy(),
  options: SecurityPreset = {}
): { user: calcClient.UserChannel; owner: PreparedTransport } {
  const owner = prepareWebSocketClient(url, options);
  const user = attachCalculatorClient(owner.transport, policy);

  owner.start();

  return { user, owner };
}

export function serveStdioProvider(options: SecurityPreset = {}) {
  const security = options.secure ? createProviderNoise(options.signBatches ?? true) : undefined;

  return ProviderProcess.serve(
    (transport) => {
      attachAllProviders(transport, options.secure ?? false);
    },
    security ? { transport: { security } } : {}
  );
}

export function prepareProcessClient(program: string, args: readonly string[], options: SecurityPreset = {}) {
  const security = clientSecurity(options);

  return ClientProcess.spawn({ program, args, ...(security ? { transport: { security } } : {}) });
}

export function spawnProcessClient(
  program: string,
  args: readonly string[],
  policy: ConfirmationPolicy = new ConfirmationPolicy(),
  options: SecurityPreset = {}
) {
  const host = prepareProcessClient(program, args, options);
  const user = attachCalculatorClient(host.transport, policy);

  host.start();

  return { user, host };
}

export async function startTcpV2Provider(withMigration = true) {
  const server = createServer((socket) => {
    const owner = ProviderStreamDriver.accept(socket);
    const channel = attachCalculatorV2Provider(owner.transport, withMigration);

    channel.subscribeClose(() => owner.dispose());
    owner.start();
  });

  server.listen(0, '127.0.0.1');
  await once(server, 'listening');

  const { port } = server.address() as AddressInfo;

  return {
    port,
    close: () => new Promise<void>((resolve) => server.close(() => resolve()))
  };
}

function bridgePorts(a: MessagePort, b: MessagePort): void {
  const forward = (from: MessagePort, to: MessagePort) => {
    from.onmessage = ({ data }: MessageEvent) => {
      try {
        if (data instanceof Uint8Array) to.postMessage(data, [data.buffer]);
        else to.postMessage(data);
      } catch {
        from.close();
        to.close();
      }
    };
  };

  forward(a, b);
  forward(b, a);
}

export async function startTcpRelay(upstreamPort: number, options: SecurityPreset = {}) {
  const server = createServer((socket) => {
    void (async () => {
      const downstreamSecurity = options.secure ? createProviderNoise(options.signBatches ?? true) : undefined;
      const downstreamOwner = ProviderStreamDriver.accept(
        socket,
        downstreamSecurity ? { transport: { security: downstreamSecurity } } : {}
      );
      let upstreamOwner: PreparedTransport;

      try {
        upstreamOwner = await prepareTcpClient(upstreamPort, options);
      } catch {
        downstreamOwner.dispose();

        return;
      }

      const channelIds: number[] = [Calculation.channelId, Login.channelId, Tracking.channelId];

      if (options.secure) channelIds.push(Vault.channelId);

      const relays = channelIds.map((channelId) => {
        const down = Relay.attach(downstreamOwner.transport, channelId, Role.Provider);
        const up = Relay.attach(upstreamOwner.transport, channelId, Role.Client);

        bridgePorts(down.port, up.port);

        return { down, up };
      });

      const teardown = () => {
        for (const { down, up } of relays) {
          down.close(ErrorCode.ClosedChannel);
          up.close(ErrorCode.ClosedChannel);
          down.port.close();
          up.port.close();
        }

        downstreamOwner.dispose();
        upstreamOwner.dispose();
      };

      socket.once('close', teardown);
      downstreamOwner.start();
      upstreamOwner.start();
    })();
  });

  server.listen(0, '127.0.0.1');
  await once(server, 'listening');

  const { port } = server.address() as AddressInfo;

  return {
    port,
    close: () => new Promise<void>((resolve) => server.close(() => resolve()))
  };
}

export { Downstream };
