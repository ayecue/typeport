import { describe, expect, it } from 'vitest';

import { FinalEventKind, Inbox } from '../../../src/streams/input/inbox.js';

describe('Inbox', () => {
  it('should wake all waiting readers on stream end', async () => {
    const inbox = new Inbox();
    const waitPromises = Promise.all([inbox.wait(), inbox.wait()]);

    inbox.end({ kind: FinalEventKind.Value, value: 6n });
    await expect(waitPromises).resolves.toEqual([undefined, undefined]);
    expect(inbox.finalEvent).toEqual({ kind: FinalEventKind.Value, value: 6n });
  });

  it('should expose the final event after queued items', () => {
    const inbox = new Inbox();

    inbox.push(1);
    inbox.end({ kind: FinalEventKind.Value, value: 1n });
    expect(inbox.finalEvent).toBeUndefined();
    expect(inbox.takeNextItem()).toBe(1);
    expect(inbox.finalEvent).toEqual({ kind: FinalEventKind.Value, value: 1n });
  });
});
