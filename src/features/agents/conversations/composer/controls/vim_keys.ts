export type VimMode = "insert" | "normal";

export interface VimState {
  mode: VimMode;
  pending: string;
  register: string;
  undo: string[];
}

export const vimStart = (): VimState => ({ mode: "insert", pending: "", register: "", undo: [] });

export interface VimEdit {
  text: string;
  caret: number;
  state: VimState;
}

const lineStart = (text: string, at: number) => text.lastIndexOf("\n", at - 1) + 1;

const lineEnd = (text: string, at: number) => {
  const end = text.indexOf("\n", at);
  return end === -1 ? text.length : end;
};

const lastOnLine = (text: string, at: number) =>
  Math.max(lineStart(text, at), lineEnd(text, at) - 1);

const isWord = (char: string | undefined) => Boolean(char && /\w/.test(char));
const isSpace = (char: string | undefined) => Boolean(char && /\s/.test(char));

const remember = (state: VimState, text: string): VimState => ({
  ...state,
  undo: [...state.undo.slice(-49), text],
});

function operate(
  operator: string,
  from: number,
  to: number,
  text: string,
  state: VimState,
  linewise: boolean,
): VimEdit {
  const [start, end] = from <= to ? [from, to] : [to, from];
  const taken = text.slice(start, end);
  const register = linewise && !taken.endsWith("\n") ? `${taken.replace(/^\n/, "")}\n` : taken;
  if (operator === "y") {
    return { text, caret: start, state: { ...state, pending: "", register } };
  }
  const next = text.slice(0, start) + text.slice(end);
  const changed = { ...remember(state, text), pending: "", register };
  if (operator === "c") return { text: next, caret: start, state: { ...changed, mode: "insert" } };
  return { text: next, caret: Math.min(start, lastOnLine(next, start)), state: changed };
}
