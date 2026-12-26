import { afterEach, describe, expect, it, vi } from 'vitest';

import { ConnectionStateKind } from '../../../src/connection/state.js';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind, type AckScope } from '../../../src/endpoint/index.js';
import { captureReportedErrors } from '../../../../duplex-transport/test/support/reported-errors.js';
import { FAILURE } from '../../support/connection/lifecycle.js';
import { RoleFixture } from '../../support/recording-role.js';

afterEach(() => vi.restoreAllMocks());

describe('the opening scope', () => {
  it('should_reject_the_controls_and_attempts_of_the_other_role', () => {
    const client = new RoleFixture(Role.Client);
    const provider = new RoleFixture(Role.Provider);

    expect(client.openingScope.postControl({ kind: FrameKind.Listen })).toBe(false);
    expect(client.openingScope.postControl(RoleFixture.createAck(1, 9))).toBe(false);
    expect(client.openingScope.postControl(RoleFixture.createRefuse(1, ErrorCode.Busy))).toBe(false);
    expect(client.openingScope.beginAttempt(RoleFixture.createOpen(1))).toBeUndefined();
    expect(client.listener.handleControlOut).not.toHaveBeenCalled();
    expect(provider.openingScope.postControl(RoleFixture.createOpen(1))).toBe(false);
    // An Ack needs an attempt, which installs its session.
    expect(provider.openingScope.postControl(RoleFixture.createAck(1, 9))).toBe(false);
    expect(provider.listener.handleControlOut).not.toHaveBeenCalled();
  });

  it('should_ignore_the_inputs_of_the_other_role', () => {
    const client = new RoleFixture(Role.Client);
    const provider = new RoleFixture(Role.Provider);

    client.connection.handleControl(RoleFixture.createOpen(1), undefined);
    provider.connection.handleControl(RoleFixture.createAck(1, 9), undefined);
    provider.connection.handleControl({ kind: FrameKind.Listen }, undefined);
    expect(client.role.inputs).toEqual([]);
    expect(provider.role.inputs).toEqual([]);
  });

  it('should_lose_its_authority_when_the_channel_closes', () => {
    const { connection, listener, openingScope } = new RoleFixture(Role.Client);

    connection.close(ErrorCode.ClosedChannel);
    vi.mocked(listener.handleControlOut).mockClear();
    expect(openingScope.isCurrent).toBe(false);
    expect(openingScope.postControl(RoleFixture.createOpen(1))).toBe(false);
    expect(openingScope.cancelControl()).toBe(false);
    expect(openingScope.close(FAILURE)).toBe(false);
    expect(listener.handleControlOut).not.toHaveBeenCalled();
    expect(connection.state).toEqual({ kind: ConnectionStateKind.End, reason: ErrorCode.ClosedChannel });
  });
});

describe('the ack scope', () => {
  it('should_permit_one_transition', () => {
    const { connection, role } = new RoleFixture(Role.Client);
    const outcomes: boolean[] = [];

    role.onInput = ({ scope }) => {
      const ackScope = scope as AckScope;

      outcomes.push(ackScope.install(RoleFixture.createSession(1)));
      outcomes.push(ackScope.install(RoleFixture.createSession(1)));
      outcomes.push(ackScope.close(FAILURE));
    };

    connection.handleControl(RoleFixture.createAck(1, 9), undefined);
    expect(outcomes).toEqual([true, false, false]);
    expect(connection.state).toMatchObject({ kind: ConnectionStateKind.Active, id: 9 });
  });

  it('should_expire_once_its_ack_was_handled', () => {
    const { connection, role } = new RoleFixture(Role.Client);

    connection.handleControl(RoleFixture.createAck(1, 9), undefined);

    const scope = role.inputs[0]!.scope as AckScope;

    expect(scope.isCurrent).toBe(false);
    expect(scope.install(RoleFixture.createSession(1))).toBe(false);
    expect(connection.state.kind).toBe(ConnectionStateKind.Init);
  });

  it('should_wait_for_a_nested_ack_that_changes_nothing', () => {
    const { connection, role } = new RoleFixture(Role.Client);
    const currency: boolean[] = [];

    role.onInput = ({ scope }) => {
      if (role.inputs.length > 1) {
        currency.push((role.inputs[0]!.scope as AckScope).isCurrent, scope.isCurrent);

        return;
      }

      connection.handleControl(RoleFixture.createAck(2, 8), undefined);
      currency.push((scope as AckScope).install(RoleFixture.createSession(1)));
    };

    connection.handleControl(RoleFixture.createAck(1, 9), undefined);
    expect(currency).toEqual([false, true, true]);
    expect(connection.activeId).toBe(9);
  });

  it('should_expire_when_a_nested_ack_installs_its_session', () => {
    const { connection, role } = new RoleFixture(Role.Client);
    const outcomes: boolean[] = [];

    role.onInput = ({ scope }) => {
      if (role.inputs.length === 1) connection.handleControl(RoleFixture.createAck(1, 8), undefined);
      outcomes.push((scope as AckScope).install(RoleFixture.createSession(1)));
    };

    connection.handleControl(RoleFixture.createAck(1, 9), undefined);
    expect(outcomes).toEqual([true, false]);
    expect(connection.activeId).toBe(8);
  });
});

describe('the attempt scope', () => {
  it('should_complete_on_the_owner_scheduler_once', () => {
    const fixture = new RoleFixture(Role.Provider);
    const onComplete = vi.fn();
    const completion = fixture.openingScope
      .beginAttempt(RoleFixture.createOpen(1))!
      .createCompletion<string>(onComplete)!;

    completion.complete('first');
    completion.complete('second');
    expect(onComplete).not.toHaveBeenCalled();
    fixture.runDeferred();
    expect(onComplete).toHaveBeenCalledExactlyOnceWith('first');
  });

  it.each(['before', 'after'])('should_drop_a_completion_when_the_channel_closes (%s it is scheduled)', (order) => {
    const fixture = new RoleFixture(Role.Provider);
    const onComplete = vi.fn();
    const completion = fixture.openingScope
      .beginAttempt(RoleFixture.createOpen(1))!
      .createCompletion<string>(onComplete)!;

    if (order === 'after') completion.complete('late');
    fixture.connection.close(ErrorCode.ClosedChannel);
    expect(completion.isCurrent).toBe(false);
    completion.complete('late');
    fixture.runDeferred();
    expect(onComplete).not.toHaveBeenCalled();
  });

  it('should_complete_when_the_scheduler_rejects_the_task', () => {
    const failure = new Error('the scheduler stopped');
    const { emit } = captureReportedErrors(failure);
    const { openingScope } = new RoleFixture(Role.Provider, {
      defer: () => {
        throw failure;
      }
    });
    const onComplete = vi.fn();

    openingScope.beginAttempt(RoleFixture.createOpen(1))!.createCompletion<string>(onComplete)!.complete('outcome');
    expect(onComplete).toHaveBeenCalledExactlyOnceWith('outcome');
    expect(emit).toHaveBeenCalledWith('uncaughtException', failure, 'uncaughtException');
  });

  it('should_have_a_single_outcome', () => {
    const { connection, listener, openingScope } = new RoleFixture(Role.Provider);
    const attempt = openingScope.beginAttempt(RoleFixture.createOpen(1))!;
    const refuse = RoleFixture.createRefuse(1, ErrorCode.HandlerFailure);

    expect(openingScope.beginAttempt(RoleFixture.createOpen(2))).toBeUndefined();
    expect(openingScope.postControl(refuse)).toBe(false);
    expect(attempt.finish(RoleFixture.createRefuse(2, ErrorCode.HandlerFailure))).toBe(false);
    expect(attempt.tryInstall(RoleFixture.createAck(2, 9), RoleFixture.createSession(2))).toBe(false);
    expect(attempt.finish(refuse)).toBe(true);
    expect(attempt.finish(refuse)).toBe(false);
    expect(attempt.tryInstall(RoleFixture.createAck(1, 9), RoleFixture.createSession(1))).toBe(false);
    expect(listener.handleControlOut).toHaveBeenCalledExactlyOnceWith(refuse, undefined);
    expect(connection.state.kind).toBe(ConnectionStateKind.Init);
    expect(openingScope.beginAttempt(RoleFixture.createOpen(2))).toBeDefined();
  });

  it('should_remain_current_without_capacity', () => {
    let hasCapacity = false;
    const { connection, openingScope } = new RoleFixture(Role.Provider, {
      tryCommitControl: (_control, _connection, transition) => {
        if (hasCapacity) transition.apply();

        return hasCapacity;
      }
    });
    const attempt = openingScope.beginAttempt(RoleFixture.createOpen(1))!;
    const [ack, session] = [RoleFixture.createAck(1, 9), RoleFixture.createSession(1)];

    expect(attempt.tryInstall(ack, session)).toBe(false);
    expect(attempt.isCurrent).toBe(true);
    hasCapacity = true;
    expect(attempt.tryInstall(ack, session)).toBe(true);
    expect(attempt.isCurrent).toBe(false);
    expect(openingScope.isCurrent).toBe(false);
    expect(connection.activeId).toBe(9);
  });
});

describe('the session scope', () => {
  it('should_replay_only_the_ack_of_its_session', () => {
    const { connection, listener, openingScope, role } = new RoleFixture(Role.Provider);
    const ack = RoleFixture.createAck(1, 9);

    openingScope.beginAttempt(RoleFixture.createOpen(1))!.tryInstall(ack, RoleFixture.createSession(1));
    connection.handleControl(RoleFixture.createOpen(1), undefined);
    expect(role.sessionScope.postControl(RoleFixture.createAck(1, 8))).toBe(false);
    expect(role.sessionScope.postControl(RoleFixture.createAck(2, 9))).toBe(false);
    expect(listener.handleControlOut).not.toHaveBeenCalled();
    expect(role.sessionScope.postControl(ack)).toBe(true);
    expect(listener.handleControlOut).toHaveBeenCalledExactlyOnceWith(ack, undefined);
  });

  it('should_not_end_a_later_session_with_the_same_ids', () => {
    const fixture = new RoleFixture(Role.Provider);
    const { connection, role } = fixture;
    const [ack, session] = [RoleFixture.createAck(1, 9), RoleFixture.createSession(1)];

    fixture.openingScope.beginAttempt(RoleFixture.createOpen(1))!.tryInstall(ack, session);
    connection.handleControl(RoleFixture.createOpen(1), undefined);

    const { sessionScope } = role;

    expect(sessionScope.session).toBe(session);
    expect(sessionScope.restart(ErrorCode.Timeout, false)).toBe(true);
    fixture.openingScope.beginAttempt(RoleFixture.createOpen(1))!.tryInstall(ack, RoleFixture.createSession(1));
    expect(connection.activeId).toBe(9);
    expect(sessionScope.isCurrent).toBe(false);
    expect(sessionScope.close(ErrorCode.Timeout, true)).toBe(false);
    expect(sessionScope.restart(ErrorCode.Timeout, true)).toBe(false);
    expect(sessionScope.postControl(ack)).toBe(false);
    expect(connection.state.kind).toBe(ConnectionStateKind.Active);
  });
});
