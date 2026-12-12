---
rs/typeport-generator-core: patch
---

`SchemaModule::minor` is the minor of the schema's version, which the folder level sets from the history
(`SchemaModule::with_minor`); it is 0 for a schema without history.
