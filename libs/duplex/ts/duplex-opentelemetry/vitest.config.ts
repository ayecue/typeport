import { mergeConfig } from 'vitest/config';
import { vitest } from '../config.ts';

// The shared export conditions select OpenTelemetry's builds for bundlers, which Node can't import itself.
export default mergeConfig(vitest, { test: { server: { deps: { inline: [/@opentelemetry\//] } } } });
