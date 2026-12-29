import { Migration } from '../conversion.generated.js';
import * as older from '../conversion.older.generated.js';

export class RuleConversion extends Migration {}

export const createTask = (level: older.Level): older.Task =>
  new older.Task({ client: 'ada', level, legacy: 7, quiet: true });
