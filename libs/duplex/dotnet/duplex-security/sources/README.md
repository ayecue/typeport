# Typeport.Duplex.Security.Sources

The C# sources of [Typeport.Duplex.Security](https://www.nuget.org/packages/Typeport.Duplex.Security) as
content files with the build action `Compile`, and no assembly: they compile into the project that references the
package, for projects that ship one assembly, such as Unity plugins. The package depends on the source packages of the
libraries Typeport.Duplex.Security references. The referencing project sets `LangVersion` to `latest`.

The [source package guide](https://github.com/ayecue/typeport/blob/main/docs/releasing.md#source-packages) describes their use.
