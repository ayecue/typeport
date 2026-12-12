export enum JsonKind {
  Null,
  Bool,
  Number,
  String,
  Array,
  Object
}

export type JsonNode = { readonly line: number; readonly column: number } & (
  | { readonly kind: JsonKind.Null }
  | { readonly kind: JsonKind.Bool; readonly value: boolean }
  | { readonly kind: JsonKind.Number; readonly text: string }
  | { readonly kind: JsonKind.String; readonly value: string }
  | { readonly kind: JsonKind.Array; readonly items: readonly JsonNode[] }
  | { readonly kind: JsonKind.Object; readonly entries: readonly JsonEntry[] }
);

export interface JsonEntry {
  readonly key: JsonNode & { readonly kind: JsonKind.String };
  readonly value: JsonNode;
}
