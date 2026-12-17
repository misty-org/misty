import { Compartment } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { toggleLineComment } from "@codemirror/commands";
import { editorSyntax } from "../../src/features/agents/context-panel/editor/plugin_syntax";
import { inspect } from "../../src/features/plugins/manifest";
import { findSyntax } from "@/shared/lib/editor_syntax";
import { registerSyntaxes } from "../../src/features/plugins/syntax";

const release = inspect(
  JSON.stringify({
    manifestVersion: 2,
    execution: "data",
    id: "sample",
    name: "Sample",
    version: "1.0.0",
    engines: { orca: ">=1.4.246" },
    capabilities: [],
    contributes: {
      syntaxes: [
        {
          id: "example",
          title: "Example",
          scopeName: "source.example",
          extensions: [".example"],
          path: "language.json",
          configuration: "comments.json",
        },
      ],
    },
  }),
  "file",
  {
    "language.json": JSON.stringify({
      scopeName: "source.example",
      patterns: [
        { match: "//.*", name: "comment.line.example" },
        { match: "\\b(let|const)\\b", name: "keyword.control.example" },
        { match: "[0-9]+", name: "constant.numeric.example" },
      ],
    }),
    "comments.json": JSON.stringify({ comments: { lineComment: "//" } }),
  },
);
if (release.unsupported.length) throw new Error(release.unsupported.join(","));
const stop = registerSyntaxes([{ enabled: true, release }]);
const language = new Compartment();
const editor = new EditorView({
  doc: "let a = 0\nlet b = 1",
  parent: document.body,
  extensions: [language.of(editorSyntax(findSyntax("index.example")!))],
});
Object.assign(window, {
  edit() {
    editor.dispatch({
      changes: { from: 0, to: editor.state.doc.length, insert: "const count = 456" },
    });
  },
  comment() {
    toggleLineComment(editor);
  },
  disable() {
    stop();
    editor.dispatch({ effects: language.reconfigure([]) });
    return findSyntax("index.example") === undefined;
  },
});
