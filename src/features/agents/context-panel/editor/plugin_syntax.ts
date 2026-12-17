// Orca's TextMate worker feeds CodeMirror decorations. Only validated token
// positions and fixed legend indexes reach the editor. No plugin CSS or code.
import {
  EditorState,
  StateEffect,
  StateField,
  type Extension,
  type Range,
  type Text,
} from "@codemirror/state";
import {
  Decoration,
  EditorView,
  ViewPlugin,
  type DecorationSet,
  type ViewUpdate,
} from "@codemirror/view";
import { codeTokenClass } from "@misty/ui";
import {
  PLUGIN_GRAMMAR_MODEL_CHARACTER_LIMIT,
  PLUGIN_GRAMMAR_MODEL_LINE_LIMIT,
} from "@plugin-protocol/grammar/plugin-grammar-protocol";
import { PluginGrammarWorkerClient } from "@plugin-protocol/grammar/plugin-grammar-worker-client";
import { PLUGIN_SYNTAX_TOKEN_TYPES } from "@plugin-protocol/grammar/plugin-syntax-token-legend";
import type { EditorSyntax } from "@/shared/lib/editor_syntax";

const tones = {
  comment: "comment",
  string: "string",
  regexp: "string",
  number: "number",
  constant: "number",
  keyword: "keyword",
  "keyword.flow": "keyword",
  type: "type",
  "variable.parameter": "property",
  "variable.predefined": "keyword",
  tag: "tag",
  "attribute.name": "property",
  "attribute.value": "string",
  delimiter: "punctuation",
  annotation: "type",
  invalid: "plain",
  emphasis: "plain",
  strong: "plain",
  function: "function",
  identifier: "plain",
  operator: "punctuation",
  "keyword.heading": "keyword",
  "string.link": "string",
  "string.raw": "string",
} as const;
const marks = PLUGIN_SYNTAX_TOKEN_TYPES.map((name) => {
  const tone = codeTokenClass(tones[name]);
  return tone ? Decoration.mark({ class: tone }) : null;
});

function decorate(doc: Text, data: Uint32Array) {
  const ranges: Range<Decoration>[] = [];
  let row = -1,
    start = 0;
  for (let i = 0; i < data.length; i += 4) {
    const mark = marks[data[i + 3]];
    if (!mark) continue;
    if (row !== data[i]) {
      row = data[i];
      start = doc.line(row + 1).from;
    }
    const from = start + data[i + 1];
    ranges.push(mark.range(from, from + data[i + 2]));
  }
  return Decoration.set(ranges);
}

function createGrammarWorker() {
  return new Worker(
    new URL(
      "../../../../../packages/plugin-protocol/grammar/plugin-grammar.worker.ts",
      import.meta.url,
    ),
    { type: "module" },
  );
}

export function editorSyntax(syntax: EditorSyntax): Extension {
  const replace = StateEffect.define<DecorationSet>();
  const tokens = StateField.define<DecorationSet>({
    create: () => Decoration.none,
    update(value, transaction) {
      for (const effect of transaction.effects) if (effect.is(replace)) return effect.value;
      return transaction.docChanged ? value.map(transaction.changes) : value;
    },
    provide: (field) => EditorView.decorations.from(field),
  });
  const parser = ViewPlugin.fromClass(
    class {
      private client = new PluginGrammarWorkerClient(
        syntax.scopeName,
        syntax.grammars,
        createGrammarWorker,
      );
      private timer?: ReturnType<typeof setTimeout>;
      private job?: AbortController;
      private failed = false;

      constructor(private view: EditorView) {
        this.schedule(0);
      }
      update(update: ViewUpdate) {
        if (update.docChanged) this.schedule(120);
      }
      destroy() {
        this.job?.abort();
        clearTimeout(this.timer);
        this.client.dispose();
      }
      private schedule(wait: number) {
        if (this.failed) return;
        this.job?.abort();
        clearTimeout(this.timer);
        this.timer = setTimeout(() => {
          void this.highlight();
        }, wait);
      }
      private async highlight() {
        const { doc } = this.view.state;
        const apply = (value: DecorationSet) => this.view.dispatch({ effects: replace.of(value) });
        if (
          doc.length > PLUGIN_GRAMMAR_MODEL_CHARACTER_LIMIT ||
          doc.lines > PLUGIN_GRAMMAR_MODEL_LINE_LIMIT
        ) {
          apply(Decoration.none);
          return;
        }
        const { signal } = (this.job = new AbortController());
        const text = doc.toString();
        const result = await this.client.tokenize(
          text,
          text.split("\n").map((line) => line.length),
          signal,
        );
        if (signal.aborted || doc !== this.view.state.doc) return;
        if (!result.ok && (result.reason === "stalled" || result.reason === "crashed"))
          this.failed = true;
        apply(result.ok ? decorate(doc, result.tokens.data) : Decoration.none);
      }
    },
  );
  const comments = syntax.configuration?.comments;
  const block = comments?.blockComment;
  const brackets = syntax.configuration?.autoClosingPairs
    ?.filter(
      ({ open, close }) =>
        open.length === 1 &&
        (open === close || { "(": ")", "[": "]", "{": "}", "<": ">" }[open] === close),
    )
    .map(({ open }) => open);
  return [
    tokens,
    parser,
    EditorState.languageData.of(() => [
      {
        ...(comments
          ? {
              commentTokens: {
                line: comments.lineComment,
                block: block && { open: block[0], close: block[1] },
              },
            }
          : {}),
        ...(brackets ? { closeBrackets: { brackets } } : {}),
      },
    ]),
  ];
}
