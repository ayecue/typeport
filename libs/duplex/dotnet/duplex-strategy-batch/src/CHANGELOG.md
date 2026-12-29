# Changelog

## 1.0.0 · 2026-12-29

### Minor changes

- `BatchStrategy` divides a 64 KiB target among ready channels and sets a 16 KiB minimum fragment budget by default. The transport writes the fragments. Prompt sends request an earlier flush while preserving order and capacity limits.
