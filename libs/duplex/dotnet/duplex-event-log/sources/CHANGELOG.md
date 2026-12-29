# Typeport.Duplex.EventLog.Sources

## 1.0.0 · 2026-12-29

### Minor changes

- `EventLogCollector` records bounded transport and channel events without payloads or peer text. Call `TryTakeLogReader` once per transport. `LostEvents` counts unread entries overwritten when the log fills.
