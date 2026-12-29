# duplex-event-log

## 1.0.0 · 2026-12-29

### Minor changes

- Record a bounded history of transport and channel events with `createEventLog`. Set the log level and capacity independently of metrics and retrieve the reader with `takeLogReader`.

- Use the numeric `LogEventKind` and `LogLevel` members when filtering events.
