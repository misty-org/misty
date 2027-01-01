import { useCallback, useEffect, useMemo, useState } from "react";
import { AppWindow, RotateCw } from "lucide-react";
import { Button, CodeBlock, Disclosure, PaneLoading, Surface, Text } from "@misty-ui/desktop";
import type {
  McpAppResourceMeta,
  McpAppTool,
  McpAppsServer,
  McpCallToolResult,
  McpReadResourceResult,
} from "@misty/agent-kit/mcp-apps";
import type { ItemOf } from "@misty/agent-kit/turns/turnItemTypes";
import { invoke } from "@api/native/invoke";
import { hasTauriInternals } from "@shared/platform/tauri";
import { McpAppSandboxFrame } from "./McpAppSandboxFrame";

interface EngineMcpAppOpened {
  serverKey: string;
  serverName: string;
  uri: string;
  html: string;
  meta: McpAppResourceMeta | null;
  sandbox: string;
  tool: McpAppTool;
  canCallTools: boolean;
}

type LoadState =
  | { status: "loading" }
  | { status: "inline"; html: string; meta: McpAppResourceMeta | null }
  | { status: "ready"; opened: EngineMcpAppOpened }
  | { status: "error"; message: string };

const asRecord = (value: unknown): Record<string, unknown> | undefined =>
  value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;

function looksLikeHtml(text: string): boolean {
  const trimmed = text.trimStart().toLowerCase();
  return (
    trimmed.startsWith("<!doctype html") ||
    trimmed.startsWith("<html") ||
    trimmed.startsWith("<div") ||
    trimmed.startsWith("<main") ||
    trimmed.startsWith("<section") ||
    trimmed.startsWith("<svg") ||
    trimmed.startsWith("<style") ||
    trimmed.startsWith("<script")
  );
}

/**
 * Checks whether an engine-emitted `mcp_app` item already carries inline HTML in its
 * `state` payload (for example, an embedded `ui://` resource with `text` HTML).
 */
function extractInlineHtml(
  state: unknown,
): { html: string; meta: McpAppResourceMeta | null } | null {
  if (typeof state === "string" && looksLikeHtml(state)) {
    return { html: state, meta: null };
  }
  const obj = asRecord(state);
  if (!obj) return null;
  if (typeof obj.html === "string" && obj.html.trim()) {
    const meta = asRecord(obj.meta) as McpAppResourceMeta | undefined;
    return { html: obj.html, meta: meta ?? null };
  }
  const mime = typeof obj.mimeType === "string" ? obj.mimeType.toLowerCase() : "";
  if (
    typeof obj.text === "string" &&
    obj.text.trim() &&
    (mime.includes("text/html") || looksLikeHtml(obj.text))
  ) {
    const metaUi = asRecord(asRecord(obj._meta)?.ui) as McpAppResourceMeta | undefined;
    return { html: obj.text, meta: metaUi ?? null };
  }
  const nested = asRecord(obj.resource);
  if (nested) {
    return extractInlineHtml(nested);
  }
  return null;
}

function buildToolResult(toolOutput: unknown, state: unknown): McpCallToolResult | undefined {
  const source = toolOutput !== undefined && toolOutput !== null ? toolOutput : state;
  if (source === undefined || source === null) return undefined;
  const obj = asRecord(source);
  if (obj && Array.isArray(obj.content)) {
    return obj as McpCallToolResult;
  }
  if (typeof source === "string") {
    return { content: [{ type: "text", text: source }] };
  }
  if (obj) {
    return {
      content: [{ type: "text", text: JSON.stringify(obj) }],
      structuredContent: obj,
    };
  }
  return { content: [{ type: "text", text: String(source) }] };
}

function errorMessageOf(cause: unknown): string {
  if (cause instanceof Error && cause.message.trim()) return cause.message;
  if (typeof cause === "string" && cause.trim()) return cause;
  const msg = asRecord(cause)?.message;
  return typeof msg === "string" && msg.trim() ? msg : "This MCP app couldn't be loaded.";
}

export interface EngineMcpAppViewProps {
  item: ItemOf<"mcp_app">;
  toolInput?: unknown;
  toolResult?: unknown;
}

export function EngineMcpAppView({ item, toolInput, toolResult }: EngineMcpAppViewProps) {
  const inline = useMemo(() => extractInlineHtml(item.state), [item.state]);
  const [reloadCount, setReloadCount] = useState(0);
  const [state, setState] = useState<LoadState>(() =>
    inline ? { status: "inline", html: inline.html, meta: inline.meta } : { status: "loading" },
  );

  const loadFromServer = useCallback(
    (forceReload: boolean) => {
      if (inline) {
        setState({ status: "inline", html: inline.html, meta: inline.meta });
        return;
      }
      if (!hasTauriInternals()) {
        setState({
          status: "error",
          message: "Interactive MCP apps require the Misty desktop host.",
        });
        return;
      }
      setState({ status: "loading" });
      void invoke<EngineMcpAppOpened>("engine_mcp_app_open", {
        request: {
          server: item.server,
          appUri: item.appUri,
          toolName: item.toolName,
          forceReload,
        },
      })
        .then((opened) => {
          setState({ status: "ready", opened });
        })
        .catch((cause: unknown) => {
          setState({ status: "error", message: errorMessageOf(cause) });
        });
    },
    [inline, item.appUri, item.server, item.toolName],
  );

  useEffect(() => {
    let active = true;
    if (inline) {
      setState({ status: "inline", html: inline.html, meta: inline.meta });
      return;
    }
    if (!hasTauriInternals()) {
      setState({
        status: "error",
        message: "Interactive MCP apps require the Misty desktop host.",
      });
      return;
    }
    setState({ status: "loading" });
    void invoke<EngineMcpAppOpened>("engine_mcp_app_open", {
      request: {
        server: item.server,
        appUri: item.appUri,
        toolName: item.toolName,
        forceReload: reloadCount > 0,
      },
    })
      .then((opened) => {
        if (active) setState({ status: "ready", opened });
      })
      .catch((cause: unknown) => {
        if (active) setState({ status: "error", message: errorMessageOf(cause) });
      });
    return () => {
      active = false;
    };
  }, [inline, item.appUri, item.server, item.toolName, reloadCount]);

  const parsedInput = useMemo(() => asRecord(toolInput) ?? {}, [toolInput]);
  const parsedResult = useMemo(
    () => buildToolResult(toolResult, item.state),
    [toolResult, item.state],
  );
  const inlineTool = useMemo<McpAppTool>(
    () => ({ name: item.toolName, title: item.title ?? item.toolName }),
    [item.title, item.toolName],
  );

  const serverBridge = useMemo<McpAppsServer>(() => {
    if (state.status === "ready") {
      const serverKey = state.opened.serverKey;
      return {
        callTool: ({ name, arguments: given }) =>
          invoke<McpCallToolResult>("engine_mcp_app_call", {
            request: { serverKey, name, arguments: given ?? {} },
          }),
        readResource: ({ uri }) =>
          invoke<McpReadResourceResult>("engine_mcp_app_read", {
            request: { serverKey, uri },
          }),
      };
    }
    return {
      callTool: () =>
        Promise.reject(
          new Error("Tool calls aren't available for an offline inline app snapshot."),
        ),
      readResource: () =>
        Promise.reject(
          new Error("Resource reads aren't available for an offline inline app snapshot."),
        ),
    };
  }, [state]);

  if (state.status === "loading") {
    return <PaneLoading inline label={`Opening ${item.server} app`} />;
  }

  if (state.status === "error") {
    const rawStateText =
      item.state !== undefined && item.state !== null
        ? typeof item.state === "string"
          ? item.state
          : JSON.stringify(item.state, null, 2)
        : "";
    return (
      <Surface tone="faint" edge="hairline" radius="lg" className="grid gap-2 px-3 py-2.5">
        <div className="flex items-center justify-between gap-2">
          <div className="flex min-w-0 items-center gap-2">
            <Text as="span" bare tone="muted" className="flex shrink-0">
              <AppWindow aria-hidden="true" />
            </Text>
            <Text size="control" weight="medium">
              {item.server}
            </Text>
            <Text size="meta" tone="muted">
              {item.toolName}
            </Text>
          </div>
          <Button
            size="sm"
            variant="secondary"
            icon={RotateCw}
            onClick={() => loadFromServer(true)}
          >
            Reload
          </Button>
        </div>
        <Text size="meta" tone="danger" role="alert" wrap>
          {state.message}
        </Text>
        {rawStateText ? (
          <Disclosure title="App state" kind="row">
            <CodeBlock code={rawStateText} wrap className="max-h-60 overflow-y-auto" />
          </Disclosure>
        ) : null}
      </Surface>
    );
  }

  if (state.status === "inline") {
    return (
      <McpAppSandboxFrame
        serverLabel={item.server}
        title={item.title ?? item.toolName}
        uri={item.appUri}
        html={state.html}
        meta={state.meta}
        server={serverBridge}
        tool={inlineTool}
        toolInput={parsedInput}
        toolResult={parsedResult}
        closeReason="The MCP app view was closed."
      />
    );
  }

  const { opened } = state;
  return (
    <McpAppSandboxFrame
      serverLabel={opened.serverName || item.server}
      title={opened.tool.title ?? opened.tool.name ?? item.toolName}
      uri={opened.uri}
      html={opened.html}
      meta={opened.meta}
      sandboxUrl={opened.sandbox}
      server={serverBridge}
      tool={opened.tool}
      toolInput={parsedInput}
      toolResult={parsedResult}
      onReload={() => setReloadCount((prev) => prev + 1)}
      closeReason="The MCP app view was closed."
    />
  );
}
