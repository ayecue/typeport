import type * as securityPageModule from './support/page.js';

declare global {
  const securityPage: typeof securityPageModule;

  interface Window {
    exchangeWithNode(hex: string): Promise<string | null>;
  }
}
