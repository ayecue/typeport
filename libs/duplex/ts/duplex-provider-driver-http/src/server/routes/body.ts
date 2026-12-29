import type { IncomingMessage } from 'node:http';

import { Status } from '../status.js';

/** Returns the status to respond with if the body is too large or incomplete. */
export function readBody(request: IncomingMessage, limit: number): Promise<Uint8Array | Status> {
  if (Number(request.headers['content-length'] ?? 0) > limit) return Promise.resolve(Status.PayloadTooLarge);

  return new Promise((resolve) => {
    const chunks: Uint8Array[] = [];
    let size = 0;

    const finish = (result: Uint8Array | Status): void => {
      request.off('data', append);
      request.off('end', complete);
      request.off('close', fail);
      resolve(result);
    };

    const append = (chunk: Uint8Array): void => {
      size += chunk.byteLength;
      if (size > limit) return finish(Status.PayloadTooLarge);
      chunks.push(chunk);
    };

    const complete = (): void => finish(concat(chunks, size));
    const fail = (): void => finish(Status.BadRequest);

    request.on('data', append);
    request.once('end', complete);
    request.once('close', fail);
    if (!request.destroyed) return;
    fail();
  });
}

/** Codecs copy with `slice`, which on a `Buffer` would return a view. */
function concat(chunks: readonly Uint8Array[], size: number): Uint8Array {
  const body = new Uint8Array(size);
  let offset = 0;

  for (const chunk of chunks) {
    body.set(chunk, offset);
    offset += chunk.byteLength;
  }

  return body;
}
