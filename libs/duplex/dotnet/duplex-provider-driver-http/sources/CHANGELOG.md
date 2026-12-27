# Typeport.Duplex.Provider.Driver.Http.Sources

## 1.0.0 · 2026-12-25

### Minor changes

- `HttpProvider` creates a session on the first valid POST and attaches channels on the hub. Include `PathBase` in the configured route. Map the GET route for the selected mode. Use `HttpExchange` on .NET Standard 2.1 or ASP.NET Core on .NET 10.
