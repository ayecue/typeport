# Typeport.Duplex.Provider.Driver.Worker.Sources

## 1.0.0 · 2026-12-29

### Minor changes

- Use `ProviderWorkerDriver.Prepare` on the provider hub with a transferred port. A .NET 10 child can use `PrepareStdio` instead. Reserve standard output for binary records.
