# duplex-event-log

## 1.0.0 · 2026-12-25

### Minor changes

- Record a bounded log of transport and route events. Enable it with `TransportOptions::with_logging(level, capacity)` from `EventLogOptions`, with a capacity from 1 to 1024 events, and read it through `transport.take_log_reader()` from `EventLogExt`. A full log discards its oldest event, which `LogReader::lost_events` counts.
