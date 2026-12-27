# Changelog

## 1.0.0 · 2026-12-25

### Minor changes

- Use the generated `ClientChannel` with a client driver. The client can handle reverse requests. Import `ConnectionFailure` as a type. For a `VersionRefusal`, compare `subject` and `conflict` with the numeric `VersionSubject` and `VersionConflict` enum members.

- If an exchange ends while an iterator or codec runs, the writer discards the uncommitted item and reports the error. A request can receive a reply as soon as its first frame commits.
