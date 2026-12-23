import { StateEffect, StateField, type EditorState } from "@codemirror/state";

interface Target {
  from: number;
  to: number;
}

const setTarget = StateEffect.define<Target | null>();

/** The code an inline edit is about. It moves along while the person types elsewhere. */
export const inlineEditTarget = StateField.define<Target | null>({
  create: () => null,
  update(value, tr) {
    let next = value;
    if (next && tr.docChanged)
      next = { from: tr.changes.mapPos(next.from, 1), to: tr.changes.mapPos(next.to, -1) };
    for (const effect of tr.effects) if (effect.is(setTarget)) next = effect.value;
    return next && next.from <= next.to ? next : null;
  },
});

export const startInlineEdit = (target: Target | null) => setTarget.of(target);

/** Where that code is now, or nothing when it is no longer the same code. */
export function findInlineEditTarget(state: EditorState, code: string): Target | undefined {
  const target = state.field(inlineEditTarget, false);
  if (target && state.sliceDoc(target.from, target.to) === code) return target;
  if (!code.trim()) return undefined;
  // The whole text was replaced, such as by an edit in another pane.
  const doc = state.doc.toString();
  const from = doc.indexOf(code);
  if (from < 0 || doc.indexOf(code, from + 1) >= 0) return undefined;
  return { from, to: from + code.length };
}
