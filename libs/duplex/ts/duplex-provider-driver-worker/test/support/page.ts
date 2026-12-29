import { exerciseWorker, type WorkerReport } from './scenario.js';

export function run(): Promise<WorkerReport> {
  return exerciseWorker(new Worker('/worker.js'));
}
