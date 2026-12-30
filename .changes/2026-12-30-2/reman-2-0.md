---
rs/reman-typeport: patch
rs/reman-es-typeport: patch
---

The `reman-typeport` worker requires reman 2.0.

Its protocol `reman-ecosystem` is now at 2.0, so reman 1 can't run it. Update reman to 2.0, then run `reman workers update`.
