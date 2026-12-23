import { once } from 'node:events';
import { readFileSync } from 'node:fs';
import { createConnection, createServer, type Server, type Socket } from 'node:net';
import { join } from 'node:path';
import { connect, createServer as createTlsServer, type TLSSocket } from 'node:tls';

import { StreamDriver } from '../../../duplex-driver-stream/src/index.js';
import { Security, SecurityRole, Transport } from '../../src/index.js';

const encryption = process.env.ENCRYPTION ?? 'none';
const clientIdentity = new Uint8Array(32).fill(1);
const serverIdentity = new Uint8Array(32).fill(2);

function readCredential(name: string): Buffer {
  return readFileSync(join(process.env.TLS_CREDENTIALS!, name));
}

function createTransport(driver: StreamDriver, role: SecurityRole): Transport {
  if (encryption !== 'noise') return new Transport(driver);

  const [identity, peer] =
    role === SecurityRole.Initiator ? [clientIdentity, serverIdentity] : [serverIdentity, clientIdentity];
  const verify = Security.createPinnedKeyVerifier([Security.derivePublicKey(peer)]);

  return new Transport(driver, { security: new Security({ role, identity, verify }) });
}

export function createClientTransport(socket: Socket): Transport {
  return createTransport(StreamDriver.createFromTcp(socket), SecurityRole.Initiator);
}

export function createServerTransport(driver: StreamDriver): Transport {
  return createTransport(driver, SecurityRole.Responder);
}

export function createSocketServer(handle: (socket: Socket) => void): Server {
  if (encryption !== 'tls') return createServer(handle);

  return createTlsServer(
    { cert: readCredential('cert.pem'), key: readCredential('key.pem'), minVersion: 'TLSv1.3' },
    handle
  );
}

const ca = encryption === 'tls' ? readCredential('cert.pem') : undefined;

async function connectTls(port: number): Promise<TLSSocket> {
  const ciphers = process.env.TLS_CIPHER!;
  const socket = connect({ port, host: '127.0.0.1', servername: 'localhost', ca, ciphers, minVersion: 'TLSv1.3' });

  await once(socket, 'secureConnect');
  if (socket.getCipher().name !== ciphers) throw new Error(`negotiated ${socket.getCipher().name}`);

  return socket;
}

export async function connectSocket(port: number): Promise<Socket> {
  if (encryption === 'tls') return connectTls(port);

  const socket = createConnection(port, '127.0.0.1');

  await once(socket, 'connect');

  return socket;
}
