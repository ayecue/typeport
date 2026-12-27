import { test } from 'vitest';

import { NodeBundle } from './bundle.js';

function createBundleTest(...entries: string[]) {
  return test.extend('bundle', { scope: 'file' }, async ({}, { onCleanup }) => {
    const bundle = await NodeBundle.create(...entries);

    onCleanup(() => bundle.remove());

    return bundle;
  });
}

export const childTest = createBundleTest('child', 'client-process');

export const threadTest = createBundleTest('thread');

/** Loads both packages from bundles of their own, as two applications would. */
export const realmTest = createBundleTest('client', 'provider')
  .extend('client', { scope: 'file' }, ({ bundle }): Promise<typeof import('./client.js')> => {
    return import(bundle.resolve('client'));
  })
  .extend('provider', { scope: 'file' }, ({ bundle }): Promise<typeof import('./provider.js')> => {
    return import(bundle.resolve('provider'));
  });
