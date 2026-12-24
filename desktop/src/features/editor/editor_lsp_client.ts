import { ChangeSet, type Text } from "@codemirror/state";
import type { EditorView } from "@codemirror/view";
import {
  hoverTooltips,
  LSPClient,
  LSPPlugin,
  serverCompletion,
  serverDiagnostics,
  signatureHelp,
  Workspace,
  type Transport,
  type WorkspaceFile,
} from "@codemirror/lsp-client";
import { publishLspDiagnostics } from "@misty/work/project/editor_diagnostics_store";
import { filePathToUri, uriToRelativePath } from "@misty/work/project/editor_lsp_types";
import { safeDocsHtml } from "./lsp_docs_html";

// Other servers than the usual ones may think for a while about a large project.
const ANSWER_MS = 20_000;

const newId = () => {
  // A page packed into the phone app isn't a secure one, which `randomUUID` needs.
  const parts = crypto.getRandomValues(new Uint32Array(4));
  return [...parts].map((part) => part.toString(16).padStart(8, "0")).join("");
};
const windowId = () => {
  const name = "misty.code-help-window";
  try {
    let id = sessionStorage.getItem(name);
    if (!id) sessionStorage.setItem(name, (id = newId()));
    return id;
  } catch {
    // The phone's packed pages have no storage, and are a window each.
    return newId();
  }
};

/** One language server serves all pages, so each message says which page it is from or for. */
const pageId = `${windowId()}|${newId()}`;

interface ServerMessage {
  id?: number | string | null;
  method?: string;
  params?: { uri?: string };
  mistyClient?: string;
}

/** The open files, which several editors may show at once. */
class OpenFiles extends Workspace {
  files: WorkspaceFile[] = [];
  private readonly views = new Map<string, Set<EditorView>>();
  /** The editor that gets the marks for problems right now. */
  private marked: EditorView | null = null;

  viewsOf = (uri: string) => [...(this.views.get(uri) ?? [])];

  openFile(uri: string, languageId: string, view: EditorView): void {
    const views = this.views.get(uri) ?? new Set();
    this.views.set(uri, views.add(view));
    if (this.getFile(uri)) return;
    const file: WorkspaceFile = {
      uri,
      languageId,
      version: 0,
      doc: view.state.doc,
      getView: (main) => {
        const open = this.views.get(uri);
        if (this.marked && open?.has(this.marked)) return this.marked;
        return main && open?.has(main) ? main : (open?.values().next().value ?? null);
      },
    };
    this.files.push(file);
    this.client.didOpen(file);
  }

  closeFile(uri: string, view: EditorView): void {
    const views = this.views.get(uri);
    views?.delete(view);
    if (views?.size) return;
    this.views.delete(uri);
    const index = this.files.findIndex((file) => file.uri === uri);
    if (index < 0) return;
    this.files.splice(index, 1);
    this.client.didClose(uri);
  }

  syncFiles() {
    const updates: { file: WorkspaceFile; prevDoc: Text; changes: ChangeSet }[] = [];
    for (const file of this.files) {
      const plugins = this.viewsOf(file.uri).flatMap((view) => LSPPlugin.get(view) ?? []);
      const edited = plugins.find(
        (it) => !it.unsyncedChanges.empty && !it.view.state.doc.eq(file.doc),
      );
      if (edited) {
        const { doc } = edited.view.state;
        const prevDoc = file.doc;
        const changes = edited.syncedDoc.eq(prevDoc)
          ? edited.unsyncedChanges
          : ChangeSet.of({ from: 0, to: prevDoc.length, insert: doc }, prevDoc.length);
        updates.push({ file, prevDoc, changes });
        file.doc = doc;
        file.version += 1;
      }
      for (const plugin of plugins) if (plugin.view.state.doc.eq(file.doc)) plugin.clear();
    }
    return updates;
  }

  displayFile(uri: string): Promise<EditorView | null> {
    return Promise.resolve(this.getFile(uri)?.getView() ?? null);
  }

  /** Marks the problems in every editor that shows the file. */
  mark(uri: string, show: () => void) {
    for (const view of this.viewsOf(uri)) {
      this.marked = view;
      show();
    }
    this.marked = null;
  }
}

export interface LspConnection {
  client: LSPClient;
  /** Begins with the server, again after it ended. The open files are sent along. */
  connect(): void;
  /** Takes in what the server says, which may be for another page. */
  receive(payload: string): void;
  /** Tells the server that this page closes. */
  leave(): void;
}

/**
 * Speaks with one project's language server. `deliver` sends messages in order, and throws when
 * the server can't be reached.
 */
export function createLspConnection({
  root,
  targetKey,
  waitMs,
  touch,
  deliver,
}: {
  root: string;
  targetKey: string;
  /** How long to collect messages before sending them. */
  waitMs: number;
  /** On a phone nothing hovers, and each tap would open the description of a name. */
  touch?: boolean;
  deliver(messages: string[]): Promise<void>;
}): LspConnection {
  let handler: ((payload: string) => void) | undefined;
  let outbox: string[] = [];
  let sending: Promise<void> | undefined;

  const send = async () => {
    if (waitMs) await new Promise((resolve) => setTimeout(resolve, waitMs));
    while (outbox.length) {
      const batch = outbox;
      outbox = [];
      try {
        await deliver(batch);
      } catch (error) {
        // Whoever asked hears it now instead of waiting for an answer that can't come.
        const message = error instanceof Error ? error.message : String(error);
        for (const text of batch) {
          const { id, method } = JSON.parse(text) as ServerMessage;
          if (id != null && method)
            handler?.(JSON.stringify({ jsonrpc: "2.0", id, error: { code: -32000, message } }));
        }
      }
    }
    sending = undefined;
  };
  const transport: Transport = {
    send(message) {
      outbox.push(JSON.stringify({ ...JSON.parse(message), mistyClient: pageId }));
      sending ??= send();
    },
    subscribe(next) {
      handler = next;
    },
    unsubscribe(old) {
      if (handler === old) handler = undefined;
    },
  };

  const problems = serverDiagnostics();
  const showProblems = problems.notificationHandlers!["textDocument/publishDiagnostics"]!;
  let files!: OpenFiles;
  const client = new LSPClient({
    rootUri: filePathToUri(root, ""),
    timeout: ANSWER_MS,
    sanitizeHTML: safeDocsHtml,
    workspace: (it) => (files = new OpenFiles(it)),
    extensions: [
      serverCompletion(),
      ...(touch ? [] : [hoverTooltips()]),
      signatureHelp(),
      problems,
    ],
    notificationHandlers: {
      "textDocument/publishDiagnostics": (_client, params) => {
        if (!Array.isArray(params?.diagnostics)) return true;
        publishLspDiagnostics(targetKey, root, params.uri, params.diagnostics);
        // Misty counts versions for all pages together, so this page's own number says nothing.
        files.mark(params.uri, () => showProblems(client, { ...params, version: undefined }));
        return true;
      },
    },
  });

  return {
    client,
    connect() {
      client.disconnect();
      client.connect(transport);
    },
    receive(payload) {
      let message: ServerMessage;
      try {
        message = JSON.parse(payload) as ServerMessage;
      } catch {
        return;
      }
      if (message.mistyClient && message.mistyClient !== pageId) return;
      const uri = message.method && message.params?.uri;
      const relative = uri && uriToRelativePath(root, uri);
      // Servers spell addresses their own way. The editor goes by one spelling.
      if (relative) message.params!.uri = filePathToUri(root, relative);
      handler?.(JSON.stringify(message));
    },
    leave() {
      void deliver([
        JSON.stringify({ jsonrpc: "2.0", method: "$/misty/bye", mistyClient: pageId }),
      ]).catch(() => undefined);
    },
  };
}
