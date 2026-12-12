# Typedef schema and duplex protocol syntax

A local VS Code extension for the repository's developers. It highlights `model.schema` files (typedef schemas) and
`model.protocol` files (duplex protocols) by their exact file names. It has no language server and no snippets.

## Install

From the repository root, build a VSIX and install it:

```sh
(cd apps/vscode && npx @vscode/vsce package --skip-license -o /tmp/typedef-schema-syntax.vsix) && code --install-extension /tmp/typedef-schema-syntax.vsix
```

Or link the folder into VS Code's extensions and restart VS Code, so grammar edits apply on the next reload:

```sh
ln -s "$PWD/apps/vscode" ~/.vscode/extensions/typeport.typedef-schema-syntax-0.1.0
```

## Grammars

- `syntaxes/typedef-schema.tmLanguage.json` (`source.typedef-schema`) follows the lexer and parser of
  `libs/typedef/rs/typedef-schema-definition`.
- `syntaxes/duplex-protocol.tmLanguage.json` (`source.duplex-protocol`) adds the protocol items of
  `libs/duplex/rs/duplex-protocol` and includes the schema grammar for everything else.

The folder isn't a pnpm workspace package and has no `reman.toml`, so `pnpm install` and the release tool ignore it.
