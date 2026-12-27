import { defineConfig } from 'vitest/config';

export default defineConfig({
  test: {
    fileParallelism: false,
    // Run native imports so Vite's export getters do not enter the measured code.
    experimental: { viteModuleRunner: false },
    testTimeout: 120_000
  }
});
