// The timers a webview and React Native both have. Anything else needs its own app's code.
declare const performance: { now(): number };
declare function requestAnimationFrame(callback: () => void): number;
declare function cancelAnimationFrame(id: number): void;
declare function setTimeout(callback: () => void, ms?: number): number;
declare function clearTimeout(id: number | undefined): void;
declare function setInterval(callback: () => void, ms?: number): number;
declare function clearInterval(id: number): void;
declare const console: { warn(...args: unknown[]): void; error(...args: unknown[]): void };
declare const crypto: {
  getRandomValues(bytes: Uint8Array): Uint8Array;
  /** React Native has none of its own. */
  randomUUID?: () => string;
};
declare function atob(base64: string): string;
declare class TextDecoder {
  decode(bytes: Uint8Array): string;
}
declare class TextEncoder {
  encode(text: string): Uint8Array;
}
declare class URL {
  constructor(address: string);
  readonly protocol: string;
  readonly host: string;
}
declare class URLSearchParams {
  constructor(from?: string | Record<string, string>);
  get(name: string): string | null;
  set(name: string, value: string): void;
  toString(): string;
}
interface AbortSignal {
  readonly aborted: boolean;
  throwIfAborted(): void;
}
declare class AbortController {
  readonly signal: AbortSignal;
  abort(): void;
}
