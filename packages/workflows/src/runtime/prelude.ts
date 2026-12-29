import { atob, btoa, Buffer, crypto, nodeCrypto, TextDecoder, TextEncoder } from "./bytes.ts";
import { ask, tell } from "./native.ts";
import * as web from "./web.ts";

let timers = 0;
const stopped = new Set<number>();
const open = new Set<number>();

function later(run: (...values: unknown[]) => void, ms = 0, ...values: unknown[]): number {
  const id = ++timers;
  open.add(id);
  void ask("sleep", { ms: Math.max(0, Number(ms) || 0) }).then(() => {
    open.delete(id);
    if (!stopped.delete(id)) run(...values);
  });
  return id;
}

function every(run: () => void, ms = 0): number {
  const id = ++timers;
  open.add(id);
  const next = () =>
    void ask("sleep", { ms: Math.max(1, Number(ms) || 1) }).then(() => {
      if (stopped.delete(id)) return void open.delete(id);
      run();
      next();
    });
  next();
  return id;
}

const stop = (id?: number) => {
  if (id !== undefined && open.has(id)) stopped.add(id);
};

const shown = (value: unknown): string => {
  if (typeof value === "string") return value;
  if (value instanceof Error) return `${value.name}: ${value.message}`;
  try {
    return JSON.stringify(value) ?? String(value);
  } catch {
    return String(value);
  }
};
const log = (...values: unknown[]) => tell("log", values.map(shown).join(" "));

const started = Date.now();

Object.assign(globalThis, web, {
  Buffer,
  TextEncoder,
  TextDecoder,
  atob,
  btoa,
  crypto,
  __crypto: nodeCrypto,
  console: { log, info: log, warn: log, error: log, debug: log, trace: log },
  setTimeout: later,
  clearTimeout: stop,
  setInterval: every,
  clearInterval: stop,
  setImmediate: (run: () => void) => later(run),
  queueMicrotask: (run: () => void) => void Promise.resolve().then(run),
  structuredClone: <T>(value: T): T =>
    value === undefined ? value : (JSON.parse(JSON.stringify(value)) as T),
  performance: { now: () => Date.now() - started },
  process: { env: {} },
  global: globalThis,
});
