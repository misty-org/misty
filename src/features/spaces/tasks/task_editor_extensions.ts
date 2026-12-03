import { Extension } from "@tiptap/core";
import type { Node as ProseNode } from "@tiptap/pm/model";
import { Plugin, PluginKey } from "@tiptap/pm/state";
import { Decoration, DecorationSet, type EditorView } from "@tiptap/pm/view";

export interface KnownTask {
  id: string;
  key: string;
  title: string;
}

const keyPattern = /\b[A-Z][A-Z0-9]{1,4}-\d+\b/g;
const keysKey = new PluginKey<DecorationSet>("taskKeys");

function keyMarks(doc: ProseNode, known: () => Map<string, KnownTask>) {
  const tasks = known();
  const marks: Decoration[] = [];
  if (!tasks.size) return DecorationSet.empty;
  doc.descendants((node, position) => {
    if (node.type.name === "codeBlock") return false;
    if (!node.isText || !node.text || node.marks.some((mark) => mark.type.name === "code"))
      return true;
    for (const match of node.text.matchAll(keyPattern)) {
      const task = tasks.get(match[0]);
      if (!task || match.index === undefined) continue;
      const from = position + match.index;
      marks.push(
        Decoration.inline(from, from + match[0].length, {
          class: "misty-task-key",
          "data-task-key": task.key,
          "data-task-title": task.title,
          "aria-label": `${task.key} ${task.title}`,
        }),
      );
    }
    return true;
  });
  return DecorationSet.create(doc, marks);
}

export function taskKeyChips(known: () => Map<string, KnownTask>, open: (task: KnownTask) => void) {
  return Extension.create({
    name: "taskKeyChips",
    addProseMirrorPlugins() {
      return [
        new Plugin<DecorationSet>({
          key: keysKey,
          state: {
            init: (_, state) => keyMarks(state.doc, known),
            apply: (transaction, old, _before, state) =>
              transaction.docChanged || transaction.getMeta(keysKey)
                ? keyMarks(state.doc, known)
                : old,
          },
          props: {
            decorations: (state) => keysKey.getState(state),
            handleClick: (_view, _position, event) => {
              const chip = (event.target as HTMLElement | null)?.closest?.("[data-task-key]");
              if (!(chip instanceof HTMLElement)) return false;
              const task = known().get(chip.dataset.taskKey ?? "");
              if (!task) return false;
              open(task);
              return true;
            },
          },
        }),
      ];
    },
  });
}

export function refreshTaskKeys(view: EditorView | undefined) {
  if (view) view.dispatch(view.state.tr.setMeta(keysKey, true));
}

const mermaidKey = new PluginKey<DecorationSet>("taskMermaid");
const drawn = new Map<string, string>();
const failed = new Set<string>();
let counter = 0;

function theme() {
  return document.documentElement.dataset.theme === "light" ? "default" : "dark";
}

async function draw(code: string): Promise<string> {
  const { default: mermaid } = await import("mermaid");
  mermaid.initialize({ startOnLoad: false, securityLevel: "strict", theme: theme() });
  counter += 1;
  const { svg } = await mermaid.render(`misty-mermaid-${counter}`, code);
  return svg;
}

function mermaidMarks(doc: ProseNode, request: (code: string) => void) {
  const marks: Decoration[] = [];
  doc.descendants((node, position) => {
    if (node.type.name !== "codeBlock") return true;
    if (String(node.attrs.language ?? "").toLowerCase() !== "mermaid") return false;
    const code = node.textContent.trim();
    if (!code) return false;
    const key = `${theme()}\u0000${code}`;
    marks.push(
      Decoration.widget(
        position + node.nodeSize,
        () => {
          const box = document.createElement("div");
          box.className = "misty-mermaid";
          box.contentEditable = "false";
          const svg = drawn.get(key);
          if (svg) box.innerHTML = svg;
          else if (failed.has(key)) {
            box.dataset.failed = "true";
            box.textContent = "This diagram couldn't be drawn.";
          } else request(code);
          return box;
        },
        { key: `mermaid:${key}:${drawn.has(key)}:${failed.has(key)}`, side: 1 },
      ),
    );
    return false;
  });
  return DecorationSet.create(doc, marks);
}

export const mermaidDiagrams = Extension.create({
  name: "mermaidDiagrams",
  addProseMirrorPlugins() {
    let view: EditorView | undefined;
    const pending = new Set<string>();
    const request = (code: string) => {
      const key = `${theme()}\u0000${code}`;
      if (pending.has(key)) return;
      pending.add(key);
      void draw(code)
        .then(
          (svg) => drawn.set(key, svg),
          () => failed.add(key),
        )
        .finally(() => {
          pending.delete(key);
          if (view) view.dispatch(view.state.tr.setMeta(mermaidKey, true));
        });
    };
    return [
      new Plugin<DecorationSet>({
        key: mermaidKey,
        view: (editorView) => {
          view = editorView;
          return { destroy: () => (view = undefined) };
        },
        state: {
          init: (_, state) => mermaidMarks(state.doc, request),
          apply: (transaction, old, _before, state) =>
            transaction.docChanged || transaction.getMeta(mermaidKey)
              ? mermaidMarks(state.doc, request)
              : old,
        },
        props: { decorations: (state) => mermaidKey.getState(state) },
      }),
    ];
  },
});
