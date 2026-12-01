import { vi } from "vitest";

type Answer = (args: Record<string, unknown>) => unknown;

const answers = new Map<string, Answer>();
const listeners = new Map<string, Set<(event: { payload: unknown }) => void>>();

const keyOf = (command: string, args?: Record<string, unknown>) =>
  command === "files_op" ? `op:${String(args?.name)}` : command;

export const invoke = vi.fn(async (command: string, args?: Record<string, unknown>) => {
  const key = keyOf(command, args);
  const answer = answers.get(key);
  if (!answer) return undefined;
  const input = command === "files_op" ? (args?.input as Record<string, unknown>) : (args ?? {});
  return answer(input);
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
    .map(([name, args]) =>
      name === "files_op" ? (args?.input as Record<string, unknown>) : (args ?? {}),
    );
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
