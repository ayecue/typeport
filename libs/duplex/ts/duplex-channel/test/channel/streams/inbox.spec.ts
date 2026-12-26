import { describe, expect, it } from 'vitest';

import { FinalEventKind, Inbox } from '../../../src/streams/input/inbox.js';

describe('Inbox', () => {
  it('should_wake_all_waiting_readers_on_stream_end', async () => {
    const inbox = new Inbox();
    const waitPromises = Promise.all([inbox.wait(), inbox.wait()]);

    inbox.end({ kind: FinalEventKind.Value, value: 6n });
    await expect(waitPromises).resolves.toEqual([undefined, undefined]);
    expect(inbox.finalEvent).toEqual({ kind: FinalEventKind.Value, value: 6n });
  });

  it('should_expose_the_final_event_after_queued_items', () => {
    const inbox = new Inbox();

    inbox.push(1);
    inbox.end({ kind: FinalEventKind.Value, value: 1n });
    expect(inbox.finalEvent).toBeUndefined();
    expect(inbox.takeNextItem()).toBe(1);
    expect(inbox.finalEvent).toEqual({ kind: FinalEventKind.Value, value: 1n });
  });
});
