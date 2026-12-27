import { execFileSync } from 'node:child_process';
import { once } from 'node:events';
import { mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { createConnection, createServer, type Server, type Socket } from 'node:net';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { connect, createServer as createTlsServer } from 'node:tls';

import { clientStreamAttachment } from '@typeport/duplex-client-driver-stream';
import { Role } from '@typeport/duplex-core';
import { providerStreamAttachment } from '@typeport/duplex-provider-driver-stream';
import { Security, SecurityRole } from '@typeport/duplex-security';
import type { PreparedTransport } from '@typeport/duplex-transport';
import { StreamDriver } from '@typeport/duplex-transport-stream';

const CLIENT_IDENTITY = new Uint8Array(32).fill(1);
const SERVER_IDENTITY = new Uint8Array(32).fill(2);
const TLS_CIPHER = process.env.TLS_CIPHER ?? 'TLS_AES_256_GCM_SHA384';

export enum EncryptionName {
  None,
  Noise,
  Tls
}

export const ENCRYPTION_NAMES = {
  [EncryptionName.None]: 'none',
  [EncryptionName.Noise]: 'noise',
  [EncryptionName.Tls]: 'tls'
};

export class Encryption {
  constructor(
    readonly name: EncryptionName,
    readonly credentials = ''
  ) {}

  static create(name: EncryptionName): Encryption {
    if (name !== EncryptionName.Tls) return new Encryption(name);

    const folder = mkdtempSync(join(tmpdir(), 'duplex-tls-'));
    const key = ['-newkey', 'ec', '-pkeyopt', 'ec_paramgen_curve:prime256v1', '-nodes', '-keyout', 'key.pem'];
    const certificate = ['-out', 'cert.pem', '-days', '2', '-subj', '/CN=localhost'];
    const extension = ['-addext', 'subjectAltName=DNS:localhost'];

    try {
      execFileSync('openssl', ['req', '-x509', ...key, ...certificate, ...extension], { cwd: folder, stdio: 'ignore' });
    } catch (error) {
      rmSync(folder, { recursive: true, force: true });
      throw error;
    }

    return new Encryption(name, folder);
  }

  static readEnvironment(): Encryption {
    const setting = process.env.ENCRYPTION ?? 'none';
    const name = [EncryptionName.None, EncryptionName.Noise, EncryptionName.Tls].find(
      (value) => ENCRYPTION_NAMES[value] === setting
    );

    if (name === undefined) throw new Error(`unknown encryption: ${setting}`);

    return new Encryption(name, process.env.TLS_CREDENTIALS);
  }

  /** The variables that the servers of every runtime read. */
  createEnvironment(): Record<string, string> {
    return { ENCRYPTION: ENCRYPTION_NAMES[this.name], TLS_CREDENTIALS: this.credentials };
  }

  dispose(): void {
    if (this.credentials === '') return;
    rmSync(this.credentials, { recursive: true });
  }

  createSocketServer(handle: (socket: Socket) => void): Server {
    if (this.name !== EncryptionName.Tls) return createServer(handle);

    const [cert, key] = [this.#readCredential('cert.pem'), this.#readCredential('key.pem')];

    return createTlsServer({ cert, key, minVersion: 'TLSv1.3' }, handle);
  }

  async connectSocket(port: number): Promise<Socket> {
    if (this.name !== EncryptionName.Tls) {
      const socket = createConnection(port, '127.0.0.1');

      await once(socket, 'connect');

      return socket;
    }

    const socket = connect({
      port,
      host: '127.0.0.1',
      servername: 'localhost',
      ca: this.#readCredential('cert.pem'),
      ciphers: TLS_CIPHER,
      minVersion: 'TLSv1.3'
    });

    await once(socket, 'secureConnect');

    const cipherName = socket.getCipher().name;

    if (cipherName !== TLS_CIPHER) {
      socket.destroy();
      throw new Error(`expected ${TLS_CIPHER}, received ${cipherName}`);
    }

    return socket;
  }

  prepareClient(socket: Socket, role: Role): PreparedTransport {
    const attachment = role === Role.Client ? clientStreamAttachment : providerStreamAttachment;

    return this.#prepare(StreamDriver.createFromTcp(socket, [attachment]), SecurityRole.Initiator);
  }

  prepareServer(driver: StreamDriver): PreparedTransport {
    return this.#prepare(driver, SecurityRole.Responder);
  }

  #prepare(driver: StreamDriver, role: SecurityRole): PreparedTransport {
    if (this.name !== EncryptionName.Noise) return driver.prepare();

    const [identity, peer] =
      role === SecurityRole.Initiator ? [CLIENT_IDENTITY, SERVER_IDENTITY] : [SERVER_IDENTITY, CLIENT_IDENTITY];
    const verify = Security.createPinnedKeyVerifier([Security.derivePublicKey(peer)]);

    return driver.prepare({ security: new Security({ role, identity, verify }) });
  }

  #readCredential(name: string): Buffer {
    return readFileSync(join(this.credentials, name));
  }
}
