# Changelog

## 1.0.0 · 2026-12-25

### Minor changes

- The shared `BatchPlanner<TRoute>` rotates among routes, groups ordered frames into batches and fragments large frames. Prompt sends request an earlier flush while preserving order and capacity limits.
