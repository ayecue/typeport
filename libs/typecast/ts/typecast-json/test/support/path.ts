import { JsonPath } from '../../src/read/path.js';

export function joinPath(...segments: (string | number | undefined)[]): JsonPath {
  let current = JsonPath.DOCUMENT;

  for (const segment of segments) current = new JsonPath(current, segment);

  return current;
}
