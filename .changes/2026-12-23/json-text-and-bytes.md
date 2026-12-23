---
rs/typecast-json: patch
ts/@typeport/typecast-json: patch
dotnet/Typeport.Typecast.Json: patch
---

JSON codecs format and read values with less work, and write the same text. TypeScript uses Node's `Buffer` for base64 where it exists, checks strings with `String.prototype.isWellFormed`, and tries at most three more precisions for a 32-bit float that needs more than six digits. Rust formats 32-bit floats directly, reads integers in one pass, and searches escaped strings with `memchr`. .NET copies strings that require no escaping directly, and escapes others without a `StringBuilder`.
