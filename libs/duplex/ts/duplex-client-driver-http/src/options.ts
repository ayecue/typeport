import { DOWNSTREAM_MODES, type Downstream } from '@typeport/duplex-transport-http';

export interface HttpOptions {
  /** An HTTP(S) URL without credentials or a fragment. Pages can use a relative URL. */
  readonly url: string;
  readonly downstream: Downstream;
  readonly fetch?: typeof fetch;
  /** Includes each batch's length header. Defaults to the providers' 16 MiB limit. */
  readonly maxPostBytes?: number;
  /** Maximum binary record size including its sequence, or decoded size of an event's batch. Defaults to 16 MiB. */
  readonly maxRecordBytes?: number;
}

const DEFAULT_LIMIT = 16 * 1024 * 1024;

interface Page {
  readonly document?: { readonly baseURI: string };
  readonly location?: { readonly href: string };
}

export class HttpSettings {
  readonly downstream: Downstream;
  readonly postUrl: string;
  readonly downstreamUrl: string;
  readonly fetch: typeof fetch;
  readonly maxPostBytes: number;
  readonly maxRecordBytes: number;

  constructor(options: HttpOptions) {
    const mode =
      typeof options.downstream === 'number' && Object.hasOwn(DOWNSTREAM_MODES, options.downstream)
        ? DOWNSTREAM_MODES[options.downstream]
        : undefined;

    if (mode === undefined) throw new TypeError(`unknown downstream mode "${options.downstream}"`);

    const url = HttpSettings.#resolveUrl(options.url);

    this.downstream = options.downstream;
    this.postUrl = url.href;
    if (mode.suffix !== '') url.pathname = url.pathname.replace(/\/+$/, '') + mode.suffix;
    this.downstreamUrl = url.href;
    this.fetch = options.fetch ?? globalThis.fetch.bind(globalThis);
    this.maxPostBytes = HttpSettings.#readLimit('maxPostBytes', options.maxPostBytes);
    this.maxRecordBytes = HttpSettings.#readLimit('maxRecordBytes', options.maxRecordBytes);
  }

  static #resolveUrl(text: string): URL {
    const { document, location } = globalThis as unknown as Page;
    const url = new URL(text, document?.baseURI ?? location?.href);

    if (
      (url.protocol !== 'http:' && url.protocol !== 'https:') ||
      url.username !== '' ||
      url.password !== '' ||
      text.includes('#')
    )
      throw new TypeError('expected an HTTP(S) URL without credentials or fragment');

    return url;
  }

  static #readLimit(name: string, limit = DEFAULT_LIMIT): number {
    if (!Number.isSafeInteger(limit) || limit <= 0) throw new RangeError(`${name} must be a positive integer`);

    return limit;
  }
}
