# Typeport.Tools

The `typeport` command and MSBuild targets that generate C# from [typeport](https://github.com/ayecue/typeport) schema
and protocol folders before compiling. The package has the `typeport` binary of each runtime identifier in
`tools/<rid>/`; before `CoreCompile`, its `TypeportGenerate` target runs `typeport generate cs` for each folder its
items name and adds the files to `Compile`, regenerating a folder only when its files or the project file changed:

```xml
<ItemGroup>
  <TypeportSchema Include="schemas/settings" Codecs="binary;json" />
  <TypeportProtocol Include="protocols/calculator" Role="client" Major="1" Namespace="App.Calculator" />
  <TypeportProtocol Include="protocols/calculator" Role="provider" Major="1" Namespace="App.Calculator" />
</ItemGroup>
```

Include only the roles your application uses. These items produce separate files in the namespaces
`App.Calculator.Client` and `App.Calculator.Provider`. Reference `Typeport.Duplex.Client` or
`Typeport.Duplex.Provider` for each corresponding role.

Reference `Typeport.Tools` with `PrivateAssets="all"`, beside the runtime packages the generated code uses, such as
`Typeport.Typecast.Binary`.
[docs/generation.md](https://github.com/ayecue/typeport/blob/main/docs/generation.md#c-with-msbuild) lists the item
metadata and properties.
