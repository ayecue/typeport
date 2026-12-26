import { describe, expect, it, vi } from 'vitest';

import { ErrorCode } from '@typeport/duplex-core';
import { ReceiveOutcomeKind, Submission } from '@typeport/duplex-transport';
import { UserChannel } from '../calculator.client.generated.js';
import { NO_CHECKS, settle } from '../support/channel.js';
import { prepareHandshake, REPLY, START } from '../support/transport/handshake.js';

describe('security handshake record capacity', () => {
  it('should_wait_for_a_notification_and_drain_the_first_record_before_the_peer_replies', async () => {
    const { owner, driver, scheduler, capacity, session } = prepareHandshake();

    vi.spyOn(driver, 'notifiesCapacity', 'get').mockReturnValue(true);
    owner.start();

    const drained = vi.fn();
    const wait = owner.transport.drain().then(drained);

    driver.resumeWrites();
    await settle();
    expect(scheduler.timerCount).toBe(0);
    expect(driver.postedBatches).toEqual([]);
    expect(drained).not.toHaveBeenCalled();
    capacity.available = START.length;
    driver.resumeWrites();
    driver.resumeWrites();
    await wait;
    expect(driver.postedBatches).toEqual([START]);
    expect(driver.lastSequence).toBe(1);
    expect(session.startHandshake).toHaveBeenCalledOnce();
    owner.dispose();
  });

  it('should_poll_for_the_reply_after_tracked_completion_and_activate_only_after_submission', async () => {
    const { owner, driver, scheduler, capacity, session } = prepareHandshake();
    const submit = driver.submit.bind(driver);

    capacity.available = START.length;
    vi.spyOn(driver, 'submit').mockImplementationOnce((batch, sequence) => {
      submit(batch, sequence);
      capacity.available = 0;
      driver.dispatch(START);

      return Submission.PENDING;
    });
    new UserChannel(owner.transport, NO_CHECKS);
    owner.start();

    const drained = vi.fn();
    const wait = owner.transport.drain().then(drained);

    driver.resumeWrites();
    expect(scheduler.timerCount).toBe(0);
    driver.completeWrite();
    scheduler.advanceTime(10);
    scheduler.drainDeferred();
    await settle();
    expect(drained).not.toHaveBeenCalled();
    expect(driver.postedBatches).toEqual([START]);
    expect(session.seal).not.toHaveBeenCalled();
    expect(scheduler.timerCount).toBe(1);
    capacity.limit = 1024;
    capacity.available = capacity.limit;
    scheduler.advanceTime(9);
    expect(driver.postedBatches).toEqual([START]);
    scheduler.advanceTime(1);
    scheduler.drainDeferred();
    await wait;
    expect(driver.postedBatches.slice(0, 2)).toEqual([START, REPLY]);
    expect(driver.postedBatches).toHaveLength(3);
    expect(session.seal).toHaveBeenCalledOnce();
    expect(scheduler.timerCount).toBe(0);
    owner.dispose();
  });

  it('should_submit_an_oversized_handshake_once_for_driver_rejection', async () => {
    const { owner, driver, scheduler, capacity } = prepareHandshake();
    const submit = vi.spyOn(driver, 'submit').mockReturnValue(Submission.fail(ErrorCode.Overload));

    capacity.limit = START.length - 1;
    owner.start();
    driver.resumeWrites();
    scheduler.advanceTime(20);
    expect(submit).toHaveBeenCalledExactlyOnceWith(START, 1);
    expect(owner.transport.endReason).toBe(ErrorCode.Overload);
    expect(scheduler.timerCount).toBe(0);
    await expect(owner.transport.drain()).rejects.toMatchObject({ code: ErrorCode.Overload });
  });

  it('should_ignore_a_stale_capacity_read_when_a_nested_resume_reuses_the_buffer_for_a_reply', () => {
    const { owner, driver, scheduler, capacity, readCapacity, session } = prepareHandshake();

    capacity.available = START.length;
    vi.spyOn(session, 'unseal').mockReturnValue({ kind: ReceiveOutcomeKind.Reply, reply: START });
    readCapacity.mockImplementationOnce(() => {
      driver.resumeWrites();
      capacity.available = 0;
      driver.dispatch(REPLY);

      return { ...capacity, available: START.length };
    });
    owner.start();
    expect(driver.postedBatches).toEqual([START]);
    expect(scheduler.timerCount).toBe(1);
    capacity.available = START.length;
    driver.resumeWrites();
    expect(driver.postedBatches).toEqual([START, START]);
    expect(scheduler.timerCount).toBe(0);
    owner.dispose();
  });

  it('should_cancel_the_capacity_timer_and_reject_drain_on_disconnect_during_a_probe', async () => {
    const { owner, driver, scheduler, capacity, readCapacity } = prepareHandshake();

    owner.start();

    const wait = owner.transport.drain();

    expect(scheduler.timerCount).toBe(1);
    readCapacity.mockImplementationOnce(() => {
      driver.disconnect();

      return { ...capacity, available: START.length };
    });
    driver.resumeWrites();
    expect(scheduler.timerCount).toBe(0);
    expect(driver.postedBatches).toEqual([]);
    await expect(wait).rejects.toMatchObject({ code: ErrorCode.ConnectionLoss });
  });

  it('should_cancel_a_stale_timer_when_the_notification_check_resumes_the_handshake', () => {
    const { owner, driver, scheduler, capacity } = prepareHandshake();

    vi.spyOn(driver, 'notifiesCapacity', 'get').mockImplementationOnce(() => {
      capacity.available = START.length;
      driver.resumeWrites();

      return false;
    });
    owner.start();
    expect(driver.postedBatches).toEqual([START]);
    expect(scheduler.timerCount).toBe(0);
    owner.dispose();
  });

  it('should_end_the_transport_when_a_capacity_probe_throws_during_drain', async () => {
    const { owner, driver, scheduler, readCapacity } = prepareHandshake();

    owner.start();

    const wait = owner.transport.drain();

    readCapacity.mockImplementationOnce(() => {
      throw new Error('capacity unavailable');
    });
    scheduler.advanceTime(10);
    expect(driver.postedBatches).toEqual([]);
    expect(scheduler.timerCount).toBe(0);
    await expect(wait).rejects.toMatchObject({ code: ErrorCode.ConnectionLoss });
  });
});
