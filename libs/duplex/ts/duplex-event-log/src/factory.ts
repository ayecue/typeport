import type { Transport } from '@typeport/duplex-transport';
import { defineObservation, type EventLogFactory } from '@typeport/duplex-transport/observation';
import { LogLevel } from './event.js';
import { EventLog } from './log.js';
import { LogReader } from './reader.js';

export interface LogOptions {
  readonly level?: LogLevel;
  readonly capacity?: number;
}

const DEFAULT_LOG_LEVEL: LogLevel = LogLevel.Warning;
const DEFAULT_LOG_CAPACITY = 64;
const MIN_LOG_CAPACITY = 1;
const MAX_LOG_CAPACITY = 1024;

export class LogConfiguration {
  readonly level: LogLevel;
  readonly capacity: number;

  private constructor(level: LogLevel, capacity: number) {
    this.level = level;
    this.capacity = capacity;
  }

  static resolve(option: LogOptions): LogConfiguration {
    const level = option.level ?? DEFAULT_LOG_LEVEL;
    const capacity = option.capacity ?? DEFAULT_LOG_CAPACITY;

    if (level !== LogLevel.Information && level !== LogLevel.Warning)
      throw new RangeError('log level must be LogLevel.Information or LogLevel.Warning');
    if (!Number.isInteger(capacity) || capacity < MIN_LOG_CAPACITY || capacity > MAX_LOG_CAPACITY)
      throw new RangeError(`log capacity must be an integer between ${MIN_LOG_CAPACITY} and ${MAX_LOG_CAPACITY}`);

    return new LogConfiguration(level, capacity);
  }
}

const readers = new WeakMap<object, LogReader>();

export function createEventLog(options: LogOptions = {}): EventLogFactory {
  const configuration = LogConfiguration.resolve(options);

  return defineObservation('events', (owner, transport) => {
    const log = new EventLog(configuration, transport);

    readers.set(owner, new LogReader(log, new WeakRef(owner)));

    return log;
  });
}

export function takeLogReader(transport: Transport): LogReader | undefined {
  const reader = readers.get(transport);

  readers.delete(transport);

  return reader;
}
