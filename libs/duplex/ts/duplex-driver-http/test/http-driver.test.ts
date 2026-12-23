import { describe, expect, it, vi } from 'vitest';

import { HttpDriver } from '../src/index.js';

function setup(maxPostBytes = 6) {
  const posts: { body: Uint8Array; resolve: (response: Response) => void }[] = [];
  const driver = new HttpDriver({
    url: 'https://example.test',
    downstream: 'long-poll',
    maxPostBytes,
    fetch: (_url, init) =>
      new Promise<Response>((resolve) => {
        if (init?.method !== 'POST') return;
        posts.push({ body: init.body as Uint8Array, resolve });
      })
  });
  const receiver = { receive: vi.fn(), handleDisconnect: vi.fn() };
  const close = driver.open(receiver);

  return { driver, posts, receiver, close };
}

function acknowledge(): Response {
  return new Response(null, { status: 204, headers: { 'duplex-transport': 'first' } });
}

describe('HttpDriver', () => {
  it('counts framed bytes until completion and splits only between batches', async () => {
    const { driver, posts, close } = setup();

    driver.send(Uint8Array.of(1));
    await Promise.resolve();
    driver.send(Uint8Array.of(2, 3));
    driver.send(Uint8Array.of(4, 5));
    driver.send(Uint8Array.of(6));
    expect(driver.getQueuedBytes()).toBe(10);
    expect(posts).toHaveLength(1);
    posts[0]!.resolve(acknowledge());
    await vi.waitFor(() => expect(posts).toHaveLength(2));
    expect(posts[1]!.body).toEqual(Uint8Array.of(2, 2, 3, 2, 4, 5));
    expect(driver.getQueuedBytes()).toBe(8);
    posts[1]!.resolve(acknowledge());
    await vi.waitFor(() => expect(posts).toHaveLength(3));
    expect(posts[2]!.body).toEqual(Uint8Array.of(1, 6));
    posts[2]!.resolve(acknowledge());
    await vi.waitFor(() => expect(driver.getQueuedBytes()).toBe(0));
    close();
  });

  it('disconnects when a single framed batch cannot fit', () => {
    const { driver, receiver, posts } = setup(129);

    driver.send(new Uint8Array(128));
    expect(receiver.handleDisconnect).toHaveBeenCalledOnce();
    expect(driver.getQueuedBytes()).toBe(0);
    expect(posts).toHaveLength(0);
  });

  it('posts immediately after reopening and ignores late responses', async () => {
    const { driver, posts, receiver, close } = setup();

    driver.send(Uint8Array.of(1));
    await Promise.resolve();
    close();

    const next = { receive: vi.fn(), handleDisconnect: vi.fn() };
    const stop = driver.open(next);

    driver.send(Uint8Array.of(2));
    await Promise.resolve();
    expect(posts[1]!.body).toEqual(Uint8Array.of(1, 2));
    posts[0]!.resolve(new Response(Uint8Array.of(2, 1, 9), { headers: { 'duplex-transport': 'old' } }));
    posts[1]!.resolve(acknowledge());
    await vi.waitFor(() => expect(driver.getQueuedBytes()).toBe(0));
    expect(receiver.receive).not.toHaveBeenCalled();
    expect(next.receive).not.toHaveBeenCalled();
    stop();
  });
});
