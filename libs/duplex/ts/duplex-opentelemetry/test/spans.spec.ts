import { context, ROOT_CONTEXT, SpanKind, SpanStatusCode, trace } from '@opentelemetry/api';
import { AsyncLocalStorageContextManager } from '@opentelemetry/context-async-hooks';
import { ErrorCode, Role } from '@typeport/duplex-core';
import { LogLevel, LogEventKind, type LogEvent } from '@typeport/duplex-event-log';
import { ChannelError, FailureCategory, HandshakeState } from '@typeport/duplex-transport';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { addLogEvents, traceRequest } from '../src/index.js';
import { Add, Count, Divide } from '@typeport/duplex-test-support/fixtures/calculator.client';
import { Peers } from './support/peers.js';
import { TraceCapture } from './support/traces.js';

describe('request spans', () => {
  afterEach(() => context.disable());

  it('should record an outgoing request under the supplied parent', async () => {
    const { tracer, listSpans } = new TraceCapture();
    const { user } = new Peers();
    const application = tracer.startSpan('application');
    const parent = trace.setSpan(ROOT_CONTEXT, application);
    const response = traceRequest(tracer, { method: 'Add', kind: SpanKind.CLIENT, parent }, () =>
      user.send(new Add({ a: 1n, b: 2n }))
    );

    expect(listSpans()).toEqual([]);
    expect(await response).toBe(3n);

    const [span, ...others] = listSpans();

    expect(others).toEqual([]);
    expect(span).toMatchObject({
      name: 'typeport.duplex.request',
      kind: SpanKind.CLIENT,
      attributes: { 'rpc.method': 'Add' },
      status: { code: SpanStatusCode.UNSET }
    });
    expect(span!.parentSpanContext?.spanId).toBe(application.spanContext().spanId);
    expect(span!.spanContext().traceId).toBe(application.spanContext().traceId);
  });

  it('should record a synchronous handler and return its value', () => {
    const { tracer, listSpans } = new TraceCapture();

    expect(traceRequest(tracer, { method: 'Add', kind: SpanKind.SERVER }, () => 3n)).toBe(3n);
    expect(listSpans()).toMatchObject([{ kind: SpanKind.SERVER, status: { code: SpanStatusCode.UNSET } }]);
    expect(listSpans()[0]!.parentSpanContext).toBeUndefined();
  });

  it('should use the active parent and activate the request span', async () => {
    context.setGlobalContextManager(new AsyncLocalStorageContextManager().enable());

    const { tracer, listSpans } = new TraceCapture();

    await tracer.startActiveSpan('application', async (application) => {
      await traceRequest(tracer, { method: 'Add', kind: SpanKind.SERVER }, async () => {
        await Promise.resolve();
        tracer.startSpan('query').end();
      });
      application.end();
    });

    const [query, request, application] = listSpans();

    expect(query!.parentSpanContext?.spanId).toBe(request!.spanContext().spanId);
    expect(request!.parentSpanContext?.spanId).toBe(application!.spanContext().spanId);
  });

  it('should record the type of a failure without its message', async () => {
    const { tracer, listSpans } = new TraceCapture();
    const { user } = new Peers();
    const division = traceRequest(tracer, { method: 'Divide', kind: SpanKind.CLIENT }, () =>
      user.send(new Divide({ dividend: 1n, divisor: 0n }))
    );

    await expect(division).rejects.toMatchObject({ name: 'ChannelError' });

    const handler = traceRequest(tracer, { method: 'Add', kind: SpanKind.CLIENT }, () =>
      user.send(new Add({ a: -1n, b: 0n }))
    );

    await expect(handler).rejects.toMatchObject({ code: ErrorCode.HandlerFailure });

    const secret = new TypeError('secret');

    expect(() =>
      traceRequest(tracer, { method: 'Add', kind: SpanKind.SERVER }, () => {
        throw secret;
      })
    ).toThrow(secret);
    await expect(
      traceRequest(tracer, { method: 'Add', kind: SpanKind.SERVER }, () => Promise.reject('secret'))
    ).rejects.toBe('secret');

    const spans = listSpans();

    expect(spans.map(({ attributes }) => attributes['error.type'])).toEqual([
      'failure',
      'handler_failure',
      'TypeError',
      '_OTHER'
    ]);

    for (const span of spans) {
      expect(span.status).toEqual({ code: SpanStatusCode.ERROR });
      expect(span.events).toEqual([]);
      expect(JSON.stringify(span.attributes)).not.toContain('secret');
    }
  });

  it('should return other thenables without reading then', async () => {
    const { tracer, listSpans } = new TraceCapture();
    const executeQuery = vi.fn((resolve: (value: number) => void) => resolve(3));
    const lazy = { then: executeQuery };
    const throwOnThen = {
      get then(): never {
        throw new Error('refused');
      }
    };
    const options = { method: 'Add', kind: SpanKind.CLIENT } as const;

    expect(traceRequest(tracer, options, () => throwOnThen)).toBe(throwOnThen);

    const result = traceRequest(tracer, options, () => lazy);

    expect(result).toBe(lazy);
    expect(executeQuery).not.toHaveBeenCalled();
    expect(await result).toBe(3);
    expect(executeQuery).toHaveBeenCalledTimes(1);
    expect(listSpans().map(({ status }) => status.code)).toEqual([SpanStatusCode.UNSET, SpanStatusCode.UNSET]);

    expect(await traceRequest(tracer, options, async () => lazy)).toBe(3);
    expect(executeQuery).toHaveBeenCalledTimes(2);
    expect(listSpans()).toHaveLength(3);
  });

  it('should return a promise whose then throws', () => {
    const { tracer, listSpans } = new TraceCapture();
    const promise = Object.defineProperty(Promise.resolve(3n), 'then', {
      value: () => {
        throw new TypeError('refused');
      }
    });

    expect(traceRequest(tracer, { method: 'Add', kind: SpanKind.CLIENT }, () => promise) === promise).toBe(true);
    expect(listSpans()[0]).toMatchObject({
      attributes: { 'error.type': 'TypeError' },
      status: { code: SpanStatusCode.ERROR }
    });
  });

  it.each([
    ['unknown code', ChannelError.reject(99 as ErrorCode)],
    ['undefined name', Object.defineProperty(new Error('refused'), 'name', { value: undefined })],
    ['empty name', Object.defineProperty(new Error('refused'), 'name', { value: '' })],
    [
      'throwing name',
      Object.defineProperty(new Error('refused'), 'name', {
        get: () => {
          throw new Error('unreadable');
        }
      })
    ]
  ])('should throw the original error with %s', async (_, error) => {
    const { tracer, listSpans } = new TraceCapture();
    const options = { method: 'Add', kind: SpanKind.SERVER } as const;
    const throwError = (): never => {
      throw error;
    };

    let thrownError: unknown;

    try {
      traceRequest(tracer, options, throwError);
    } catch (exception) {
      thrownError = exception;
    }

    expect(thrownError === error).toBe(true);
    expect(
      await traceRequest(tracer, options, async () => throwError()).catch((rejection: unknown) => rejection === error)
    ).toBe(true);
    expect(listSpans().map(({ attributes }) => attributes['error.type'])).toEqual(['_OTHER', '_OTHER']);
  });

  it('should end the span after the callback consumed a stream', async () => {
    const { tracer, listSpans } = new TraceCapture();
    const { user } = new Peers();
    const total = await traceRequest(tracer, { method: 'Count', kind: SpanKind.CLIENT }, async () => {
      const response = user.send(new Count({ to: 3 }));

      await response.start();
      for await (const _ of response) expect(listSpans()).toEqual([]);

      return response.end();
    });

    expect(total).toBe(3n);
    expect(listSpans()).toHaveLength(1);
  });
});

describe('span events', () => {
  it('should preserve the exported names of health transitions', () => {
    const { tracer, listSpans } = new TraceCapture();
    const span = tracer.startSpan('application');
    const session = {
      transport: undefined,
      channel: 'calculator',
      role: Role.Client,
      sessionSequence: 1,
      handshakeState: undefined,
      reason: undefined,
      failureCategory: undefined,
      coreVersion: undefined,
      protocolVersion: undefined
    };

    addLogEvents(span, [
      { ...session, sequence: 2, level: LogLevel.Warning, kind: LogEventKind.HealthDegradation },
      { ...session, sequence: 3, level: LogLevel.Information, kind: LogEventKind.HealthRecovery }
    ]);
    span.end();

    expect(listSpans()[0]!.events.map(({ name }) => name)).toEqual([
      'typeport.duplex.health_unhealthy',
      'typeport.duplex.health_recovered'
    ]);
  });

  it('should add the events of a connection', async () => {
    const { tracer, listSpans } = new TraceCapture();
    const { user, disconnect, logReader } = new Peers();

    await traceRequest(tracer, { method: 'Add', kind: SpanKind.CLIENT }, async (span) => {
      await user.send(new Add({ a: 1n, b: 2n }));
      disconnect();
      addLogEvents(span, logReader.read());
    });

    const { events } = listSpans()[0]!;

    expect(events.map(({ name }) => name)).toEqual([
      'typeport.duplex.session_activated',
      'typeport.duplex.channel_closed',
      'typeport.duplex.transport_error'
    ]);
    expect(events.map(({ attributes }) => attributes)).toEqual([
      { 'typeport.duplex.level': 'information', 'typeport.duplex.role': 'client' },
      {
        'typeport.duplex.level': 'information',
        'typeport.duplex.role': 'client',
        'typeport.duplex.reason': 'connection_loss'
      },
      { 'typeport.duplex.level': 'warning', 'typeport.duplex.reason': 'connection_loss' }
    ]);
  });

  it.each([
    [HandshakeState.Idle, 'idle', FailureCategory.Read, 'read'],
    [HandshakeState.InFlight, 'in_flight', FailureCategory.Write, 'write'],
    [HandshakeState.Validating, 'validating', FailureCategory.Flush, 'flush'],
    [HandshakeState.Processing, 'processing', FailureCategory.Framing, 'framing'],
    [HandshakeState.Success, 'success', FailureCategory.Security, 'security']
  ] as const)(
    'should name handshake state %s as %s and failure category %s as %s',
    (handshakeState, state, failureCategory, category) => {
      const { tracer, listSpans } = new TraceCapture();
      const span = tracer.startSpan('application');
      const event: LogEvent = {
        sequence: 4,
        level: LogLevel.Warning,
        kind: LogEventKind.ChannelClosureForOverload,
        transport: 'memory',
        channel: 'calculator',
        role: Role.Provider,
        sessionSequence: 2,
        handshakeState,
        reason: undefined,
        failureCategory,
        coreVersion: undefined,
        protocolVersion: { major: 1, minor: 1 }
      };

      addLogEvents(span, [event]);
      span.end();

      const [spanEvent] = listSpans()[0]!.events;

      expect(spanEvent!.name).toBe('typeport.duplex.channel_closed_for_overload');
      expect(spanEvent!.attributes).toEqual({
        'typeport.duplex.level': 'warning',
        'typeport.duplex.role': 'provider',
        'typeport.duplex.failure_category': category,
        'typeport.duplex.handshake_state': state
      });
    }
  );
});
