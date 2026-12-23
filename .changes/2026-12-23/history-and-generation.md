---
rs/typeport-cli: patch
rs/typedef-commands: minor
rs/typedef-schema: patch
rs/typedef-schema-history: patch
rs/reman-typeport: patch
rs/reman-es-typeport: patch
---

`typeport generate` reports conflicting outputs before writing. `typeport lock` validates the requested definitions and their open dependencies before locking, and `typeport check` verifies generated notes. The Reman worker reads versions and lock state from `.history/*.data` and recognizes imports across whitespace and comments.
