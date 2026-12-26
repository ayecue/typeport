import type { LogLevel } from './factory.js';
import type { LogEvent, EndDetails } from './event.js';
import type { EventLog } from './log.js';

/** Single-reader cursor for a transport's bounded event log. Refers to the transport only weakly. */
export class LogReader {
  readonly #log: EventLog;
  readonly #transport: WeakRef<object> | undefined;

  /** Without a transport, the reader never reports that its log is detached. */
  constructor(log: EventLog, transport?: WeakRef<object>) {
    this.#log = log;
    this.#transport = transport;
  }

  get level(): LogLevel {
    return this.#log.level;
  }

  get capacity(): number {
    return this.#log.capacity;
  }

  get unreadCount(): number {
    return this.#log.unreadCount;
  }

  get lostEvents(): number {
    return this.#log.lostEvents;
  }

  get isSaturated(): boolean {
    return this.#log.isSaturated;
  }

  get isEnded(): boolean {
    return this.#log.isEnded;
  }

  /** The transport was collected without an observed end, so the log can't receive further events. */
  get isDetached(): boolean {
    return !this.isEnded && this.#transport !== undefined && this.#transport.deref() === undefined;
  }

  get endDetails(): EndDetails | undefined {
    return this.#log.endDetails;
  }

  read(limit = this.#log.capacity): readonly LogEvent[] {
    return this.#log.readEvents(limit);
  }
}
