# Typeport syntax highlighting for VS Code

The extension recognizes `model.schema` and `model.protocol` by filename. The [protocol grammar](syntaxes/duplex-protocol.tmLanguage.json) includes the [schema grammar](syntaxes/typedef-schema.tmLanguage.json).

## Install

Run these commands in `apps/vscode/`:

```sh
npx @vscode/vsce package --skip-license -o typeport.vsix
code --install-extension typeport.vsix
```

For local development on macOS or Linux, link this directory instead:

```sh
ln -s "$PWD" ~/.vscode/extensions/typeport.typedef-schema-syntax-0.1.0
```

Reload VS Code after editing either grammar. Run `node --test test/grammar.test.mjs` to check shared rules and declaration names.
