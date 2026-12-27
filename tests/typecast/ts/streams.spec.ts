import { readFileSync, writeFileSync } from 'node:fs';
import { join, resolve } from 'node:path';

import { describe, expect, it } from 'vitest';

import { BinaryReader, BinaryWriter, LengthEnvelope } from '@typeport/typecast-binary';
import { JsonReader, JsonWriter, NewlineEnvelope } from '@typeport/typecast-json';
import { RecordStream } from '@typeport/typecast-stream';
import * as binDecl from '@typeport/typecast-test-support/binary/declarations';
import * as jsonDecl from '@typeport/typecast-test-support/json/declarations';

type StreamEnvelope = typeof LengthEnvelope.instance | typeof NewlineEnvelope.instance;

interface ComplexVector {
  readonly schema: string;
  readonly name: string;
  readonly maxChars: number;
  readonly greeting: string;
  readonly extensions: readonly string[];
  readonly variableKey: string;
  readonly variableValue: string;
  readonly aliasKey: string;
  readonly aliasValues: readonly string[];
  readonly textPerLine: number;
  readonly tagsPerLine: number;
  readonly ratio: number;
}

interface StreamVector {
  readonly chunkSize: number;
  readonly text: string;
  readonly filePath: string;
  readonly fileAppend: boolean;
}

const vector = JSON.parse(readFileSync(resolve('tests/typecast/vectors/compatibility.json'), 'utf8')) as {
  readonly complex: ComplexVector;
  readonly streams: StreamVector;
};

function encloseAll(envelope: StreamEnvelope, payloads: readonly Uint8Array[]): Uint8Array {
  const parts = payloads.map((payload) => RecordStream.enclose(envelope, payload));
  const total = parts.reduce((sum, part) => sum + part.length, 0);
  const out = new Uint8Array(total);
  let offset = 0;

  for (const part of parts) {
    out.set(part, offset);
    offset += part.length;
  }

  return out;
}

function splitStream(envelope: StreamEnvelope, bytes: Uint8Array, chunkSize: number): Uint8Array[] {
  const stream = new RecordStream(envelope);
  const records: Uint8Array[] = [];

  for (let offset = 0; offset < bytes.length; offset += chunkSize) {
    const chunk = bytes.subarray(offset, Math.min(offset + chunkSize, bytes.length));

    stream.process(chunk, (record) => records.push(record.slice()));
  }

  expect(stream.isEmpty).toBe(true);

  return records;
}

function buildBinaryTool(v: ComplexVector): binDecl.Tool {
  return new binDecl.Tool({
    schema: v.schema,
    settings: new binDecl.Settings({
      name: v.name,
      maxChars: v.maxChars,
      greeting: v.greeting,
      level: binDecl.Level.Warning,
      signal: binDecl.Signal.Hang,
      extensions: [...v.extensions],
      levels: new Map([
        [binDecl.Level.Error, binDecl.Signal.Kill],
        [binDecl.Level.Warning, binDecl.Signal.Hang]
      ]),
      features: new Map([
        [binDecl.Feature.NumberLiterals, true],
        [binDecl.Feature.StrictMode, false]
      ]),
      variables: { [v.variableKey]: v.variableValue },
      aliases: { [v.aliasKey]: [...v.aliasValues] },
      lineLimits: new binDecl.LineLimits({ textPerLine: v.textPerLine, tagsPerLine: v.tagsPerLine }),
      ratio: v.ratio
    }),
    dialect: binDecl.Dialect.MiniScript
  });
}

function buildJsonTool(v: ComplexVector): jsonDecl.Tool {
  return new jsonDecl.Tool({
    schema: v.schema,
    settings: new jsonDecl.Settings({
      name: v.name,
      maxChars: v.maxChars,
      greeting: v.greeting,
      level: jsonDecl.Level.Warning,
      signal: jsonDecl.Signal.Hang,
      extensions: [...v.extensions],
      levels: new Map([
        [jsonDecl.Level.Error, jsonDecl.Signal.Kill],
        [jsonDecl.Level.Warning, jsonDecl.Signal.Hang]
      ]),
      features: new Map([
        [jsonDecl.Feature.NumberLiterals, true],
        [jsonDecl.Feature.StrictMode, false]
      ]),
      variables: { [v.variableKey]: v.variableValue },
      aliases: { [v.aliasKey]: [...v.aliasValues] },
      lineLimits: new jsonDecl.LineLimits({ textPerLine: v.textPerLine, tagsPerLine: v.tagsPerLine }),
      ratio: v.ratio
    }),
    dialect: jsonDecl.Dialect.MiniScript
  });
}

describe('complex values and framed streams', () => {
  it('should preserve complex structs and union streams across binary and json', () => {
    const folder = process.env.TYPEPORT_EXCHANGE;
    const expectedBinTool = buildBinaryTool(vector.complex);
    const expectedJsonTool = buildJsonTool(vector.complex);
    const expectedBinOutputs: binDecl.Output[] = [
      new binDecl.Output.Text({ value: vector.streams.text }),
      new binDecl.Output.File({ path: vector.streams.filePath, append: vector.streams.fileAppend }),
      new binDecl.Output.Nothing()
    ];
    const expectedJsonOutputs: jsonDecl.Output[] = [
      new jsonDecl.Output.Text({ value: vector.streams.text }),
      new jsonDecl.Output.File({ path: vector.streams.filePath, append: vector.streams.fileAppend }),
      new jsonDecl.Output.Nothing()
    ];

    const encodeBinTool = () => {
      const w = new BinaryWriter();

      expectedBinTool.write(w);

      return w.getBytes();
    };

    const encodeJsonTool = () => {
      const w = new JsonWriter();

      expectedJsonTool.writeJson(w);

      return w.toBytes();
    };

    const encodeBinStream = () =>
      encloseAll(
        LengthEnvelope.instance,
        expectedBinOutputs.map((item) => {
          const w = new BinaryWriter();

          item.write(w);

          return w.getBytes();
        })
      );
    const encodeNdjsonStream = () =>
      encloseAll(
        NewlineEnvelope.instance,
        expectedJsonOutputs.map((item) => {
          const w = new JsonWriter();

          item.writeJson(w);

          return w.toBytes();
        })
      );

    const toolBinBytes = folder ? new Uint8Array(readFileSync(join(folder, 'dotnet-tool.bin'))) : encodeBinTool();
    const toolJsonBytes = folder ? new Uint8Array(readFileSync(join(folder, 'dotnet-tool.json'))) : encodeJsonTool();
    const binStreamBytes = folder
      ? new Uint8Array(readFileSync(join(folder, 'dotnet-outputs.bin.stream')))
      : encodeBinStream();
    const ndjsonBytes = folder
      ? new Uint8Array(readFileSync(join(folder, 'dotnet-outputs.ndjson')))
      : encodeNdjsonStream();

    const reader = new BinaryReader(toolBinBytes);

    expect(binDecl.Tool.read(reader)).toEqual(expectedBinTool);
    reader.verifyEnd();

    expect(jsonDecl.Tool.readJson(JsonReader.parse(Buffer.from(toolJsonBytes).toString('utf8')))).toEqual(
      expectedJsonTool
    );

    const decodedBin = splitStream(LengthEnvelope.instance, binStreamBytes, vector.streams.chunkSize).map((record) => {
      const r = new BinaryReader(record);
      const value = binDecl.Output.read(r);

      r.verifyEnd();

      return value;
    });

    expect(decodedBin).toEqual(expectedBinOutputs);

    const decodedJson = splitStream(NewlineEnvelope.instance, ndjsonBytes, vector.streams.chunkSize).map((record) =>
      jsonDecl.Output.readJson(JsonReader.parse(Buffer.from(record).toString('utf8')))
    );

    expect(decodedJson).toEqual(expectedJsonOutputs);

    if (!folder) return;

    writeFileSync(join(folder, 'typescript-tool.bin'), encodeBinTool());
    writeFileSync(join(folder, 'typescript-tool.json'), encodeJsonTool());
    writeFileSync(join(folder, 'typescript-outputs.bin.stream'), encodeBinStream());
    writeFileSync(join(folder, 'typescript-outputs.ndjson'), encodeNdjsonStream());
  });
});
