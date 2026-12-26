import { once } from 'node:events';

import { onTestFinished } from 'vitest';
import { WebSocket } from 'ws';
import { handleError } from '@typeport/handle-error';

import { CalculatorRouter, type Add } from '../../../duplex-channel/test/calculator.provider.generated.js';
import { WebSocketListener, type WebSocketListenerOptions } from '../../src/index.js';

export const limits = Object.freeze({ maxPayload: 65536, maxPendingBytes: 65536 });
export const origin = 'https://app.example';
export const options = Object.freeze<WebSocketListenerOptions>({
  ...limits,
  path: '/duplex',
  origin,
  maxConnections: 1,
  configure: () => ({ dispose() {} })
});

export class Calculator extends CalculatorRouter {
  override handleAdd({ a, b }: Add): bigint {
    return a + b;
  }
}

export async function listen(overrides: Partial<WebSocketListenerOptions> = {}) {
  const listener = new WebSocketListener({ ...options, ...overrides });

  onTestFinished(() => listener.dispose());

  const { port } = await listener.listen(0, '127.0.0.1');

  return { listener, url: `ws://127.0.0.1:${port}/duplex` };
}

export async function connectSocket(url: string): Promise<WebSocket> {
  const socket = new WebSocket(url);

  await once(socket, 'open');

  return socket;
}

export function captureErrors(listener: WebSocketListener): unknown[] {
  const errors: unknown[] = [];

  handleError.add(listener, (error) => {
    errors.push(error);

    return true;
  });

  return errors;
}

export async function getRejection(url: string, pageOrigin = origin): Promise<number> {
  const socket = new WebSocket(url, { origin: pageOrigin });

  return new Promise((resolve, reject) => {
    socket.once('unexpected-response', (_request, response) => {
      response.resume();
      resolve(response.statusCode!);
    });
    socket.once('open', () => {
      socket.terminate();
      reject(new Error('Unexpected successful upgrade'));
    });
    socket.on('error', reject);
  });
}
