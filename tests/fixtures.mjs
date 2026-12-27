import assert from 'node:assert/strict';
import { readdirSync, readFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { join, resolve } from 'node:path';

export const repoRoot = resolve(import.meta.dirname, '..');

const duplexSupportRequire = createRequire(join(repoRoot, 'libs/duplex/ts/duplex-test-support/package.json'));
const { Ajv2020 } = duplexSupportRequire('ajv/dist/2020.js');

const SHARED_JSON_FILES = [
  'tests/duplex/fixtures/batches.json',
  'tests/duplex/fixtures/delivery.json',
  'tests/duplex/vectors/e2e.json',
  'tests/typedef/vectors/compatibility.json',
  'tests/typecast/vectors/compatibility.json'
];

function readJson(relativePath) {
  return JSON.parse(readFileSync(join(repoRoot, relativePath), 'utf8'));
}

function compileSchema(relativeSchemaPath) {
  const ajv = new Ajv2020({ allErrors: true });

  return ajv.compile(readJson(relativeSchemaPath));
}

function assertValid(validate, data, label) {
  if (validate(data)) return;

  const details = (validate.errors ?? [])
    .map((error) => `${error.instancePath || '/'} ${error.message ?? 'invalid'}`)
    .join('; ');

  assert.fail(`${label} failed schema validation: ${details}`);
}

function validateBinaryFixture() {
  const validate = compileSchema('tests/duplex/schema/binary.schema.json');
  const binary = readJson('tests/duplex/fixtures/binary.json');

  assert.ok(Object.keys(binary).length > 0, 'binary.json must not be empty');
  assertValid(validate, binary, 'tests/duplex/fixtures/binary.json');
}

function validateDuplexScenarios() {
  const validate = compileSchema('tests/duplex/schema/scenario.schema.json');
  const scenarioDir = join(repoRoot, 'tests/duplex/scenarios');
  const files = readdirSync(scenarioDir).filter((file) => file.endsWith('.json'));

  assert.ok(files.length > 0, 'scenarios directory must not be empty');
  for (const file of files) {
    const scenario = JSON.parse(readFileSync(join(scenarioDir, file), 'utf8'));

    assertValid(validate, scenario, `tests/duplex/scenarios/${file}`);
  }
}

export function validateSharedFixtures() {
  validateBinaryFixture();
  validateDuplexScenarios();

  for (const relative of SHARED_JSON_FILES) {
    const parsed = readJson(relative);

    assert.equal(typeof parsed, 'object', `${relative} must be a JSON object`);
    assert.ok(parsed !== null, `${relative} must not be null`);
  }
}
