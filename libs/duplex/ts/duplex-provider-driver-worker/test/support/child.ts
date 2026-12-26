import { ProviderProcess } from '../../src/process.js';
import { serveEcho } from './service.js';

ProviderProcess.serve(serveEcho);
// Standard output carries the records, so neither line may reach it.
console.log('ready');
console.error('último');
if (process.argv.includes('--stubborn')) setInterval(() => {}, 1000);
