---
rs/typecast-binary-layout-rs: none
rs/typecast-binary-layout-cs: none
ts/@typeport/duplex-channel: none
---

Fix the generated Rust for messages that flatten a struct with text or lists, and the field order in generated C# readers when a flattened struct gains a field in a later minor.
