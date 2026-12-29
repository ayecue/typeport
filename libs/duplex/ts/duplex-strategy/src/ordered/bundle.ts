export const COMMON_BUNDLE_ID = -1;

enum CommonBundle {
  Common = COMMON_BUNDLE_ID
}

export type Bundle = CommonBundle | { readonly key: number };

export const Bundle = {
  COMMON: CommonBundle.Common,

  createWithKey(key: number): Bundle {
    return { key };
  },

  getId(bundle: Bundle): number {
    return bundle === CommonBundle.Common ? COMMON_BUNDLE_ID : bundle.key;
  }
};
