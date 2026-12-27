import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';

const { contributes } = JSON.parse(readFileSync(new URL('../package.json', import.meta.url)));
const grammars = new Map(
  contributes.grammars.map(({ language, path }) => [
    language,
    JSON.parse(readFileSync(new URL(`../${path}`, import.meta.url)))
  ])
);

test('should_load_the_shared_schema_rules_for_protocol_files', () => {
  const schema = grammars.get('typedef-schema');
  const protocol = grammars.get('duplex-protocol');
  const imports = protocol.patterns.filter(({ include }) => !include.startsWith('#'));

  assert(imports.length > 0);
  for (const { include } of imports) {
    const [scope, rule] = include.split('#');
    assert.equal(scope, schema.scopeName);
    assert(Object.hasOwn(schema.repository, rule), rule);
  }
});

test('should_match_named_declarations_only_at_word_boundaries', () => {
  const declarations = grammars.get('typedef-schema').repository.declarations.patterns;
  const protocol = grammars.get('duplex-protocol').repository.protocol.patterns;

  for (const [patterns, keyword, scope] of [
    [declarations, 'struct', 'entity.name.type.typedef'],
    [protocol, 'message', 'entity.name.function.message.duplex']
  ]) {
    const rule = patterns.find(({ captures }) => captures?.[2]?.name === scope);
    const pattern = new RegExp(rule.match);
    assert.deepEqual(pattern.exec(`${keyword} Counter_1`).slice(1), [keyword, 'Counter_1']);
    assert.equal(pattern.exec(`other_${keyword} Counter_1`), null);
    assert.equal(pattern.exec(`${keyword} 1Counter`), null);
  }
});

test('should_resolve_every_internal_repository_reference_and_compile_patterns', () => {
  function walk(node, repository, language) {
    if (!node || typeof node !== 'object') return;
    if (Array.isArray(node)) {
      for (const item of node) walk(item, repository, language);
      return;
    }
    if (typeof node.include === 'string' && node.include.startsWith('#')) {
      const ruleName = node.include.slice(1);
      assert(Object.hasOwn(repository, ruleName), `${language} missing repository rule #${ruleName}`);
    }
    for (const key of ['match', 'begin', 'end']) {
      if (typeof node[key] === 'string') {
        assert.doesNotThrow(
          () => new RegExp(node[key], 'u'),
          `${language} invalid regex in ${key}: ${node[key]}`
        );
      }
    }
    for (const value of Object.values(node)) walk(value, repository, language);
  }

  for (const [language, grammar] of grammars) {
    assert(grammar.repository && typeof grammar.repository === 'object', `${language} has repository`);
    walk(grammar.patterns, grammar.repository, language);
    walk(grammar.repository, grammar.repository, language);
  }
});
