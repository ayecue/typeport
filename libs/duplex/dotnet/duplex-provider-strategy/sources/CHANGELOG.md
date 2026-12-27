# Typeport.Duplex.Provider.Strategy.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- Call `GetSession()` on the hub thread to bind and submit outgoing provider notifications. A `ProviderSession` belongs to one active connection. Obtain a new session after reconnecting.
