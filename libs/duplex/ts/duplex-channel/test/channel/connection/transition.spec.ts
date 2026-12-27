import { afterEach, describe, expect, it, vi } from 'vitest';

import { ConnectionStateKind } from '../../../src/connection/state.js';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { FrameKind, type AckScope } from '../../../src/endpoint/index.js';
import { captureReportedErrors } from '../../../../duplex-transport/test/support/reported-errors.js';
import { FAILURE } from '../../support/connection/lifecycle.js';
import { RoleFixture } from '../../support/recording-role.js';

afterEach(() => vi.restoreAllMocks());

describe('the handshake scope', () => {
  it('should reject the controls and attempts of the other role', () => {
    const client = new RoleFixture(Role.Client);
    const provider = new RoleFixture(Role.Provider);

    expect(client.handshakeScope.postControl({ kind: FrameKind.Listen })).toBe(false);
    expect(client.handshakeScope.postControl(RoleFixture.createAck(1, 9))).toBe(false);
    expect(client.handshakeScope.postControl(RoleFixture.createRefuse(1, ErrorCode.Busy))).toBe(false);
    expect(client.handshakeScope.beginAttempt(RoleFixture.createOpen(1))).toBeUndefined();
    expect(client.listener.handleControlOut).not.toHaveBeenCalled();
    expect(provider.handshakeScope.postControl(RoleFixture.createOpen(1))).toBe(false);
    // An Ack needs an attempt, which installs its session.
    expect(provider.handshakeScope.postControl(RoleFixture.createAck(1, 9))).toBe(false);
    expect(provider.listener.handleControlOut).not.toHaveBeenCalled();
  });

  it('should ignore the inputs of the other role', () => {
    const client = new RoleFixture(Role.Client);
    const provider = new RoleFixture(Role.Provider);

    client.connection.handleControl(RoleFixture.createOpen(1), undefined);
    provider.connection.handleControl(RoleFixture.createAck(1, 9), undefined);
    provider.connection.handleControl({ kind: FrameKind.Listen }, undefined);
    expect(client.role.inputs).toEqual([]);
    expect(provider.role.inputs).toEqual([]);
  });

  it('should lose its authority when the channel closes', () => {
    const { connection, listener, handshakeScope } = new RoleFixture(Role.Client);

    connection.close(ErrorCode.ClosedChannel);
    vi.mocked(listener.handleControlOut).mockClear();
    expect(handshakeScope.isCurrent).toBe(false);
    expect(handshakeScope.postControl(RoleFixture.createOpen(1))).toBe(false);
    expect(handshakeScope.cancelControl()).toBe(false);
    expect(handshakeScope.close(FAILURE)).toBe(false);
    expect(listener.handleControlOut).not.toHaveBeenCalled();
    expect(connection.state).toEqual({ kind: ConnectionStateKind.End, reason: ErrorCode.ClosedChannel });
  });
});

describe('the ack scope', () => {
  it('should permit one transition', () => {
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

  it('should expire once its ack was handled', () => {
    const { connection, role } = new RoleFixture(Role.Client);

    connection.handleControl(RoleFixture.createAck(1, 9), undefined);

    const scope = role.inputs[0]!.scope as AckScope;

    expect(scope.isCurrent).toBe(false);
    expect(scope.install(RoleFixture.createSession(1))).toBe(false);
    expect(connection.state.kind).toBe(ConnectionStateKind.Init);
  });

  it('should wait for a nested ack that changes nothing', () => {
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

  it('should expire when a nested ack installs its session', () => {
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
  it('should complete on the owner scheduler once', () => {
    const fixture = new RoleFixture(Role.Provider);
    const onComplete = vi.fn();
    const completion = fixture.handshakeScope
      .beginAttempt(RoleFixture.createOpen(1))!
      .createCompletion<string>(onComplete)!;

    completion.complete('first');
    completion.complete('second');
    expect(onComplete).not.toHaveBeenCalled();
    fixture.runDeferred();
    expect(onComplete).toHaveBeenCalledExactlyOnceWith('first');
  });

  it.each(['before', 'after'])('should drop a completion when the channel closes (%s it is scheduled)', (order) => {
    const fixture = new RoleFixture(Role.Provider);
    const onComplete = vi.fn();
    const completion = fixture.handshakeScope
      .beginAttempt(RoleFixture.createOpen(1))!
      .createCompletion<string>(onComplete)!;

    if (order === 'after') completion.complete('late');
    fixture.connection.close(ErrorCode.ClosedChannel);
    expect(completion.isCurrent).toBe(false);
    completion.complete('late');
    fixture.runDeferred();
    expect(onComplete).not.toHaveBeenCalled();
  });

  it('should complete when the scheduler rejects the task', () => {
    const failure = new Error('the scheduler stopped');
    const { emit } = captureReportedErrors(failure);
    const { handshakeScope } = new RoleFixture(Role.Provider, {
      defer: () => {
        throw failure;
      }
    });
    const onComplete = vi.fn();

    handshakeScope.beginAttempt(RoleFixture.createOpen(1))!.createCompletion<string>(onComplete)!.complete('outcome');
    expect(onComplete).toHaveBeenCalledExactlyOnceWith('outcome');
    expect(emit).toHaveBeenCalledWith('uncaughtException', failure, 'uncaughtException');
  });

  it('should have a single outcome', () => {
    const { connection, listener, handshakeScope } = new RoleFixture(Role.Provider);
    const attempt = handshakeScope.beginAttempt(RoleFixture.createOpen(1))!;
    const refuse = RoleFixture.createRefuse(1, ErrorCode.HandlerFailure);

    expect(handshakeScope.beginAttempt(RoleFixture.createOpen(2))).toBeUndefined();
    expect(handshakeScope.postControl(refuse)).toBe(false);
    expect(attempt.finish(RoleFixture.createRefuse(2, ErrorCode.HandlerFailure))).toBe(false);
    expect(attempt.tryInstall(RoleFixture.createAck(2, 9), RoleFixture.createSession(2))).toBe(false);
    expect(attempt.finish(refuse)).toBe(true);
    expect(attempt.finish(refuse)).toBe(false);
    expect(attempt.tryInstall(RoleFixture.createAck(1, 9), RoleFixture.createSession(1))).toBe(false);
    expect(listener.handleControlOut).toHaveBeenCalledExactlyOnceWith(refuse, undefined);
    expect(connection.state.kind).toBe(ConnectionStateKind.Init);
    expect(handshakeScope.beginAttempt(RoleFixture.createOpen(2))).toBeDefined();
  });

  it('should remain current without capacity', () => {
    let hasCapacity = false;
    const { connection, handshakeScope } = new RoleFixture(Role.Provider, {
      tryCommitControl: (_control, _connection, transition) => {
        if (hasCapacity) transition.apply();

        return hasCapacity;
      }
    });
    const attempt = handshakeScope.beginAttempt(RoleFixture.createOpen(1))!;
    const [ack, session] = [RoleFixture.createAck(1, 9), RoleFixture.createSession(1)];

    expect(attempt.tryInstall(ack, session)).toBe(false);
    expect(attempt.isCurrent).toBe(true);
    hasCapacity = true;
    expect(attempt.tryInstall(ack, session)).toBe(true);
    expect(attempt.isCurrent).toBe(false);
    expect(handshakeScope.isCurrent).toBe(false);
    expect(connection.activeId).toBe(9);
  });
});

describe('the session scope', () => {
  it('should replay only the ack of its session', () => {
    const { connection, listener, handshakeScope, role } = new RoleFixture(Role.Provider);
    const ack = RoleFixture.createAck(1, 9);

    handshakeScope.beginAttempt(RoleFixture.createOpen(1))!.tryInstall(ack, RoleFixture.createSession(1));
    connection.handleControl(RoleFixture.createOpen(1), undefined);
    expect(role.sessionScope.postControl(RoleFixture.createAck(1, 8))).toBe(false);
    expect(role.sessionScope.postControl(RoleFixture.createAck(2, 9))).toBe(false);
    expect(listener.handleControlOut).not.toHaveBeenCalled();
    expect(role.sessionScope.postControl(ack)).toBe(true);
    expect(listener.handleControlOut).toHaveBeenCalledExactlyOnceWith(ack, undefined);
  });

  it('should not end a later session with the same ids', () => {
    const fixture = new RoleFixture(Role.Provider);
    const { connection, role } = fixture;
    const [ack, session] = [RoleFixture.createAck(1, 9), RoleFixture.createSession(1)];

    fixture.handshakeScope.beginAttempt(RoleFixture.createOpen(1))!.tryInstall(ack, session);
    connection.handleControl(RoleFixture.createOpen(1), undefined);

    const { sessionScope } = role;

    expect(sessionScope.session).toBe(session);
    expect(sessionScope.restart(ErrorCode.Timeout, false)).toBe(true);
    fixture.handshakeScope.beginAttempt(RoleFixture.createOpen(1))!.tryInstall(ack, RoleFixture.createSession(1));
    expect(connection.activeId).toBe(9);
    expect(sessionScope.isCurrent).toBe(false);
    expect(sessionScope.close(ErrorCode.Timeout, true)).toBe(false);
    expect(sessionScope.restart(ErrorCode.Timeout, true)).toBe(false);
    expect(sessionScope.postControl(ack)).toBe(false);
    expect(connection.state.kind).toBe(ConnectionStateKind.Active);
  });
});
