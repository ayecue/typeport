# Typeport.Typecast.Json.Sources

The C# sources of [Typeport.Typecast.Json](https://www.nuget.org/packages/Typeport.Typecast.Json) as content files with
the build action `Compile`, and no assembly: they compile into the project that references the package, for projects
that ship one assembly, such as Unity plugins. The package depends on the source packages of the libraries
Typeport.Typecast.Json references. The referencing project sets `LangVersion` to `latest`.

[Source packages](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages) describes their use.
