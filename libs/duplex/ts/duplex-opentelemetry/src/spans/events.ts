import { FailureCategory, HandshakeState } from '@typeport/duplex-transport';
import type { Attributes, Span } from '@opentelemetry/api';
import { LogLevel, LogEventKind, type LogEvent } from '@typeport/duplex-event-log';
import { Names, ROLE_ATTRIBUTE, SCOPE_NAME } from '../names.js';

const EVENT_NAMES: Readonly<Record<LogEventKind, string>> = {
  [LogEventKind.SessionActivation]: 'session_activated',
  [LogEventKind.SessionEnd]: 'session_ended',
  [LogEventKind.ChannelClosure]: 'channel_closed',
  [LogEventKind.ChannelClosureForOverload]: 'channel_closed_for_overload',
  [LogEventKind.HandshakeFailure]: 'handshake_failure',
  [LogEventKind.HandshakeRefusal]: 'handshake_refused',
  [LogEventKind.HealthDegradation]: 'health_unhealthy',
  [LogEventKind.HealthRecovery]: 'health_recovered',
  [LogEventKind.TransportEnd]: 'transport_ended',
  [LogEventKind.TransportError]: 'transport_error'
};

const SpanEvents = {
  addLogEvents(this: void, span: Span, events: Iterable<LogEvent>): void {
    for (const event of events) {
      span.addEvent(`${SCOPE_NAME}.${EVENT_NAMES[event.kind]}`, SpanEvents.createAttributes(event));
    }
  },

  createAttributes({ level, role, reason, failureCategory, handshakeState }: LogEvent): Attributes {
    const attributes: Attributes = { [`${SCOPE_NAME}.level`]: Names.toSnakeCase(LogLevel[level]) };
    const code = reason === undefined ? undefined : Names.getErrorCodeName(reason);

    if (role !== undefined) attributes[ROLE_ATTRIBUTE] = Names.getRoleName(role);
    if (code !== undefined) attributes[`${SCOPE_NAME}.reason`] = code;
    if (failureCategory !== undefined)
      attributes[`${SCOPE_NAME}.failure_category`] = Names.toSnakeCase(FailureCategory[failureCategory]);
    if (handshakeState !== undefined)
      attributes[`${SCOPE_NAME}.handshake_state`] = Names.toSnakeCase(HandshakeState[handshakeState]);

    return attributes;
  }
};

/** Log events have no timestamp, so the span events get the time of this call. */
export const addLogEvents: (span: Span, events: Iterable<LogEvent>) => void = SpanEvents.addLogEvents;
