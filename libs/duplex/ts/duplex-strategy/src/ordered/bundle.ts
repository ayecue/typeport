export const COMMON_BUNDLE_ID = -1;

export type Bundle = 'common' | { readonly key: number };

export const Bundle = {
  COMMON: 'common' as Bundle,

  createWithKey(key: number): Bundle {
    return { key };
  },

  getId(bundle: Bundle): number {
    return bundle === 'common' ? COMMON_BUNDLE_ID : bundle.key;
  }
};
