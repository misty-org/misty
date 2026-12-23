// The timers a webview and React Native both have. Anything else needs its own app's code.
declare const performance: { now(): number };
declare function requestAnimationFrame(callback: () => void): number;
declare function cancelAnimationFrame(id: number): void;
declare function setTimeout(callback: () => void, ms?: number): number;
declare function clearTimeout(id: number): void;
