import { LogLevel } from '../../src/event.js';
import type { TransportEventSink } from '@typeport/duplex-transport/observation';
import { LogConfiguration } from '../../src/factory.js';
import { EventLog } from '../../src/log.js';
import { LogReader } from '../../src/reader.js';

/** A log with no transport owner, so only an explicit end can retire it. */
export function createStandaloneLog(capacity: number): { log: TransportEventSink; reader: LogReader } {
  const log = new EventLog(LogConfiguration.resolve({ level: LogLevel.Information, capacity }), 'memory');

  return { log, reader: new LogReader(log) };
}
