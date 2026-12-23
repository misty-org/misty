// The timers a webview and React Native both have. Anything else needs its own app's code.
declare const performance: { now(): number };
declare function requestAnimationFrame(callback: () => void): number;
declare function cancelAnimationFrame(id: number): void;
declare function setTimeout(callback: () => void, ms?: number): number;
declare function clearTimeout(id: number): void;
declare const crypto: { getRandomValues(bytes: Uint8Array): Uint8Array };
declare function atob(base64: string): string;
declare class TextDecoder {
  decode(bytes: Uint8Array): string;
}
declare class TextEncoder {
  encode(text: string): Uint8Array;
}
