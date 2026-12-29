import { vi } from "vitest";

type Answer = (args: Record<string, unknown>) => unknown;

const answers = new Map<string, Answer>();
const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();

/** An op of Files is keyed `op:<name>`. */
const keyOf = (command: string, args?: Record<string, unknown>) =>
  command === "files_op" ? `op:${String(args?.name)}` : command;

/** What an op was given. */
const inputOf = (command: string, args?: Record<string, unknown>): Record<string, unknown> =>
  command === "files_op" ? (args?.input as Record<string, unknown>) : (args ?? {});

export const invoke = vi.fn(async (command: string, args?: Record<string, unknown>) => {
  const key = keyOf(command, args);
  const answer = answers.get(key);
  if (!answer) return undefined;
  return answer(inputOf(command, args));
});

export function answer(command: string, value: unknown | Answer) {
  answers.set(command, typeof value === "function" ? (value as Answer) : () => value);
}

export function refuse(command: string, message: string) {
  answers.set(command, () => {
    throw new Error(message);
  });
}

export function resetNative() {
  answers.clear();
  invoke.mockClear();
}

export function sent(command: string): Record<string, unknown>[] {
  return invoke.mock.calls
    .filter(([name, args]) => keyOf(name, args) === command)
    .map(([name, args]) => inputOf(name, args));
}

export function emit(event: string, payload: unknown) {
  for (const listener of [...(listeners.get(event) ?? [])]) listener({ payload });
}

export const webview = {
  getCurrentWebview: () => ({
    listen: async (event: string, listener: (event: { payload: unknown }) => void) => {
      const set = listeners.get(event) ?? new Set();
      set.add(listener);
      listeners.set(event, set);
      return () => set.delete(listener);
    },
  }),
};

export const flush = () => new Promise((resolve) => setTimeout(resolve, 0));
