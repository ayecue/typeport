import { BinaryReader, BinaryWriter } from '@typeport/typecast-binary';
import { JsonReader, JsonWriter } from '@typeport/typecast-json';

import { Gauge, Reading } from './generated/gauge.js';
import { Ruler, Unit } from './generated/ruler.js';

const gauge = new Gauge({
  ruler: new Ruler({ length: 3, marks: 7 }),
  unit: Unit.Inch,
  reading: new Reading.Measured({ value: new Ruler({ marks: 9 }) })
});
const binary = new BinaryWriter();
const json = new JsonWriter();

gauge.write(binary);
gauge.writeJson(json);

const fromBinary = Gauge.read(new BinaryReader(binary.getBytes()));
const fromJson = Gauge.readJson(JsonReader.parse(json.getText()));

if (fromBinary.ruler.marks !== 7 || fromJson.unit !== Unit.Inch || fromJson.label !== 'gauge') {
  throw new Error('the round trip changed the gauge');
}
