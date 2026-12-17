import { useState } from "react";
import { act, cleanup, render, fireEvent, screen, waitFor } from "@testing-library/react";
import { syntaxTree } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import { EditorState } from "@codemirror/state";
import { afterEach, beforeAll, beforeEach, expect, it, vi } from "vitest";
import { workspaceDocuments, documentHeading } from "./workspace_documents";
import { markdownSourceLinks, suggestDocumentLinks } from "./markdown_source_links";
import WorkspaceMarkdownDocument from "./WorkspaceMarkdownDocument";
import WorkspaceSourcePreview from "@/features/agents/context-panel/editor/WorkspaceSourcePreview";

const mocks = vi.hoisted(() => ({
  save: vi.fn(),
  external: vi.fn(),
  notice: vi.fn(),
  dirty: vi.fn(),
  claim: vi.fn(() => () => {}),
}));
vi.mock("@misty/ui", async (load) => ({ ...(await load<object>()), notify: mocks.notice }));
vi.mock("@/shared/platform/open_external_link", () => ({ openSystemExternalLink: mocks.external }));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn() }));
vi.mock("@/features/app-windows", () => ({
  useWorkspaceViewFocused: () => true,
  useWorkspaceViewId: () => "view",
  useSpaceWindowStore: () => "space",
}));
vi.mock("@/features/agents/project_repository", () => ({
  isMarkdownFile: (name: string) => /\.(md|markdown|mdx)$/i.test(name),
}));
vi.mock("@/features/agents/personal/agent_account", () => ({ useAgentAccountId: () => "account" }));
vi.mock("@/features/agents/context-panel/files/files_store", () => ({
  fileName: (path: string) => path.split("/").at(-1),
  useFilesStore: (pick: (state: unknown) => unknown) =>
    pick({ saveFile: mocks.save, setFileDirty: mocks.dirty }),
}));
vi.mock("@/features/agents/context-panel/project_api", () => ({ errorText: String }));
vi.mock("@/shared/lib/editor_syntax", () => ({ usePluginSyntax: () => null }));
vi.mock("@/features/agents/context-panel/editor/plugin_syntax", () => ({ editorSyntax: () => [] }));
vi.mock("@/features/agents/context-panel/editor/HtmlPreview", () => ({ HtmlPreview: () => null }));
vi.mock("@/features/agents/context-panel/editor/FilePreviewPane", () => ({
  FilePreviewPane: () => null,
}));
vi.mock("@/features/agents/context-panel/editor/MarkdownPreview", () => ({
  MarkdownPreview: () => null,
}));
vi.mock("@/features/agents/context-panel/editor/editor_settings", () => ({
  useEditorWordWrap: () => false,
}));
vi.mock("@/features/agents/context-panel/editor/focused_line", () => ({
  useFocusedLine: { setState: vi.fn(), getState: () => ({}) },
}));
vi.mock("@/features/shortcuts", () => ({ claimShortcuts: mocks.claim }));

beforeAll(() => {
  Range.prototype.getClientRects ??= () => [] as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect ??= () => new DOMRect(0, 0, 0, 0);
  Element.prototype.scrollIntoView ??= () => undefined;
});
beforeEach(() => {
  vi.clearAllMocks();
});
afterEach(cleanup);

function setup(files = ["docs/Overview.md", "docs/Guide.md"]) {
  const drafts = new Map<string, string>();
  const source = {
    index: vi.fn(async () => files),
    read: vi.fn(async () => "# Outline\n\n## Scope"),
    drafts: () => drafts,
  };
  const opened = vi.fn();
  const documents = workspaceDocuments(source, opened);
  const unmount = documents.mount();
  const editor = markdownSourceLinks(documents);
  return { drafts, source, opened, documents, editor, unmount };
}

function Source({
  editor,
  initial = "",
  privateBuffer = false,
}: {
  editor: ReturnType<typeof markdownSourceLinks>;
  initial?: string;
  privateBuffer?: boolean;
}) {
  const [text, setText] = useState(initial);
  return (
    <WorkspaceSourcePreview
      path="/approved/docs/Readme.md"
      content={{ kind: "text", text: initial, mtimeMs: 1, size: initial.length, truncated: false }}
      binding={{
        text,
        saved: initial,
        privateBuffer,
        saving: false,
        onSave: mocks.save,
        onChange: setText,
        symbols: {
          relative: "docs/Readme.md",
          index: async () => [],
          read: async () => undefined,
          search: async () => [],
          open: vi.fn(),
          drafts: () => new Map(),
        },
        markdown: { documents: editor, shown: false, onShow: () => {}, render: () => null },
      }}
    />
  );
}
const active = () => EditorView.findFromDOM(document.querySelector(".cm-content")!)!;
async function choose(label: string) {
  fireEvent.keyDown(screen.getByRole("button", { name: "Editor commands" }), { key: "Enter" });
  fireEvent.click(await screen.findByRole("menuitem", { name: label }));
}

it("inserts and follows a document in CodeMirror using the live editor commands, without saving", async () => {
  const { editor, source, opened } = setup();
  render(<Source editor={editor} initial="Guide" />);
  const view = active();
  await waitFor(() => expect(syntaxTree(view.state).topNode.name).toBe("Document"));
  await act(async () => view.dispatch({ selection: { anchor: 0, head: 5 } }));
  await choose("Insert document link");
  await waitFor(() => expect(view.state.doc.toString()).toBe("[[Guide]]"));
  await screen.findByText("Unsaved");
  expect(document.querySelector(".misty-document-link")?.textContent).toBe("[[Guide]]");
  await choose("Open document link");
  await waitFor(() =>
    expect(opened).toHaveBeenCalledExactlyOnceWith({ relative: "docs/Guide.md" }),
  );
  expect(mocks.save).not.toHaveBeenCalled();
  expect(source.read).not.toHaveBeenCalled();
});

it("offers a real typing completion and preserves the editor’s existing closing brackets", async () => {
  const { editor, source } = setup();
  render(<Source editor={editor} />);
  const view = active();
  await waitFor(() => expect(syntaxTree(view.state).topNode.name).toBe("Document"));
  await act(async () => {
    view.focus();
    view.dispatch({
      changes: { from: 0, insert: "[[Gui]]" },
      selection: { anchor: 5 },
      userEvent: "input.type",
    });
  });
  const option = await screen.findByRole("option", { name: /Guide/ });
  expect(option.textContent).toContain("docs/Guide.md");
  fireEvent.mouseDown(option);
  await waitFor(() => expect(view.state.doc.toString()).toBe("[[Guide]]"));
  expect(source.index).toHaveBeenCalledOnce();
  expect(mocks.save).not.toHaveBeenCalled();
});

it("requires the modifier for source navigation and ignores inline and fenced examples", async () => {
  const { editor, opened } = setup();
  render(<Source editor={editor} initial={"[[Guide|Go]]\n`[[Guide]]`\n~~~\n[[Guide]]\n~~~"} />);
  const view = active();
  await waitFor(() => expect(syntaxTree(view.state).topNode.name).toBe("Document"));
  await waitFor(() => expect(document.querySelectorAll(".misty-document-link")).toHaveLength(1));
  vi.spyOn(view, "posAtCoords").mockReturnValue(4);
  const element = document.querySelector(".misty-document-link")!;
  fireEvent.mouseDown(element, { button: 0, ctrlKey: true });
  await waitFor(() =>
    expect(opened).toHaveBeenCalledExactlyOnceWith({ relative: "docs/Guide.md" }),
  );
  expect(mocks.external).not.toHaveBeenCalled();
});

it("never suggests, decorates or exposes link commands from a private editor", async () => {
  const { editor, source } = setup();
  render(<Source editor={editor} initial="[[Guide]]" privateBuffer />);
  await waitFor(() => expect(syntaxTree(active().state).topNode.name).toBe("Document"));
  expect(screen.queryByRole("button", { name: "Editor commands" })).toBeNull();
  expect(document.querySelector("[data-markdown-documents]")).toBeNull();
  expect(source.index).not.toHaveBeenCalled();
});

it("resolves preview aliases and headings against drafts without loading links from code or images", async () => {
  const { documents, source, drafts, opened } = setup();
  drafts.set("docs/Guide.md", "# Draft\n~~~\n## Scope\n~~~\n\n## Scope");
  const text =
    "See [[Guide#Scope|Read about scope]] and `[[Guide]]`.\n\n![Cover](https://example.test/cover)";
  render(
    <WorkspaceMarkdownDocument
      path="docs/index.md"
      text={text}
      onOpen={vi.fn()}
      onDocument={documents.open}
    />,
  );
  expect(source.index).not.toHaveBeenCalled();
  expect(screen.queryByRole("img")).toBeNull();
  expect(screen.queryByRole("button", { name: "Guide" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Read about scope" }));
  await waitFor(() =>
    expect(opened).toHaveBeenCalledExactlyOnceWith({
      relative: "docs/Guide.md",
      line: 6,
      column: 1,
    }),
  );
  expect(source.read).toHaveBeenCalledExactlyOnceWith("docs/Guide.md");
  expect(mocks.external).not.toHaveBeenCalled();
});

it("qualifies duplicate titles, rejects ambiguous or unindexed targets and rechecks the listing on open", async () => {
  const files = [
    "notes/Guide.md",
    "help/Guide.md",
    "help/Foo#2.mdx",
    "ignore.ts",
    "../Break.md",
    "/outside.md",
    ".git/README.md",
    "bad|pipe.md",
  ];
  const { source, documents, opened } = setup(files);
  expect((await documents.suggest("Gui")).map((x) => x.target)).toEqual([
    "help/Guide.md",
    "notes/Guide.md",
  ]);
  expect((await documents.suggest("")).map((x) => x.target)).toEqual([
    "help/Foo#2.mdx",
    "help/Guide.md",
    "notes/Guide.md",
  ]);
  expect(source.index).toHaveBeenCalledOnce();
  await documents.open("Guide");
  expect(mocks.notice).toHaveBeenLastCalledWith(
    expect.objectContaining({ message: expect.stringMatching(/Several/) }),
  );
  await documents.open("../Break.md");
  await documents.open("https://example.test/file.md");
  files.splice(0, 2);
  await documents.open("help/Guide.md");
  expect(opened).not.toHaveBeenCalled();
  expect(source.read).not.toHaveBeenCalled();
  expect(mocks.external).not.toHaveBeenCalled();
});

it("drops discoveries and in-flight heading reads when their mounted owner changes", async () => {
  const { source, documents, opened, unmount } = setup();
  let finish!: (text: string) => void;
  source.read.mockImplementationOnce(
    () =>
      new Promise<string>((resolve) => {
        finish = resolve;
      }),
  );
  const opening = documents.open("Guide#Scope");
  await waitFor(() => expect(source.read).toHaveBeenCalledOnce());
  const suggestion = documents.suggest("Gui");
  unmount();
  documents.mount();
  finish("## Scope");
  await opening;
  expect(await suggestion).toEqual([]);
  expect(opened).not.toHaveBeenCalled();
});

it("ignores malformed and oversized contexts without requesting the file index", async () => {
  const { documents, source } = setup();
  for (const doc of [
    "[x]",
    "[[name|",
    "[[a]",
    "[[あ".padEnd(2048, "あ"),
    "`[[Gui",
    "~~~\n[[Gui",
    "![[Gui",
    "\\[[Gui",
  ]) {
    const state = EditorState.create({ doc, selection: { anchor: doc.length } });
    expect(
      await suggestDocumentLinks(documents, { state, pos: doc.length, aborted: false }),
    ).toBeNull();
  }
  expect(source.index).not.toHaveBeenCalled();
});

it("matches repeated and setext headings, skipping fences and normalizing unicode", () => {
  const text = "~~~\r# Café\r~~~\rCafé\r====\r# Café\r## Next section".normalize("NFD");
  expect(documentHeading(text, "Café")).toBe(4);
  expect(documentHeading(text, "café-1")).toBe(6);
  expect(documentHeading(text, "next-section")).toBe(7);
  expect(documentHeading(text, "missing")).toBeUndefined();
});
