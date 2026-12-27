# Typeport.Tools

Generate C# bindings before compilation. Add the build tool, runtime and definition folders to your project:

```xml
<ItemGroup>
  <PackageReference Include="Typeport.Tools" Version="1.0.0" PrivateAssets="all" />
  <PackageReference Include="Typeport.Typecast.Binary" Version="1.0.0" />
  <PackageReference Include="Typeport.Duplex.Client" Version="1.0.0" />
  <TypeportSchema Include="schemas/settings" Codecs="binary" />
  <TypeportProtocol Include="protocols/calculator" Role="client" Namespace="App.Calculator" />
</ItemGroup>
```

MSBuild compiles the generated files automatically. List imported schemas as `TypeportSchema` items so edits trigger regeneration. For both roles, add a second protocol item with `Role="provider"` and reference `Typeport.Duplex.Provider`.

[MSBuild options](https://github.com/ayecue/typeport/blob/main/docs/generation.md#c-with-msbuild)
