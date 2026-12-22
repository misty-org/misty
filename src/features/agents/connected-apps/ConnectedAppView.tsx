import { useEffect, useRef, useState } from "react";
import { PaneLoading, Surface, Text } from "@misty/ui";
import {
  mountMcpApp,
  type McpAppResourceMeta,
  type McpAppTool,
  type McpCallToolResult,
  type McpReadResourceResult,
} from "@misty/runtime/mcp-apps";
import { invoke } from "@/native/invoke";
import { hostTheme } from "./app_host_theme";
import { openExternalLink } from "@/shared/platform/open_external_link";

interface ViewOpened {
  connection: string;
  uri: string;
  html: string;
  meta: McpAppResourceMeta | null;
  sandbox: string;
  tool: McpAppTool;
  result: McpCallToolResult | null;
}

interface ViewCall {
  toolSlug: string;
  arguments: Record<string, unknown>;
  account: string;
}

type ViewState =
  | { status: "loading" }
  | { status: "none" }
  | { status: "ready"; opened: ViewOpened }
  | { status: "error"; message: string };

const executeTool = /(^|[._])integration[._]execute$/;
const directSlug = /^MCP_[A-Z0-9_]+$/;
const viewMaxHeight = 540;

const record = (value: unknown): Record<string, unknown> | undefined =>
  value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;

function viewCallOf(args: unknown): ViewCall | null {
  const given = record(args);
  const slug = given?.tool_slug;
  if (typeof slug !== "string" || !directSlug.test(slug)) return null;
  const account = given?.account;
  return {
    toolSlug: slug,
    arguments: record(given?.arguments) ?? {},
    account: typeof account === "string" ? account.trim() : "",
  };
}

export function hasConnectedAppView(step: { name: string; state: string; args?: unknown }) {
  return (
    step.state === "completed" && executeTool.test(step.name) && viewCallOf(step.args) !== null
  );
}

function shapedOf(value: unknown): unknown {
  if (typeof value === "string") {
    try {
      return JSON.parse(value);
    } catch {
      return undefined;
    }
  }
  if (Array.isArray(value)) {
    const text = value.map(record).find((part) => part?.type === "text")?.text;
    return shapedOf(text);
  }
  const content = record(value)?.content;
  return Array.isArray(content) ? shapedOf(content) : value;
}

function resultOf(stepResult: unknown): McpCallToolResult | undefined {
  const shaped = record(shapedOf(stepResult));
  if (!shaped || !("data" in shaped)) return undefined;
  const data = shaped.data;
  const structured = record(data);
  return {
    content: [{ type: "text", text: typeof data === "string" ? data : JSON.stringify(data) }],
    ...(structured ? { structuredContent: structured } : {}),
  };
}

function messageOf(cause: unknown): string {
  const message = record(cause)?.message;
  return typeof message === "string" && message ? message : "The app's view couldn't be shown.";
}

function AppViewFrame({
  opened,
  input,
  fallback,
}: {
  opened: ViewOpened;
  input: Record<string, unknown>;
  fallback: McpCallToolResult | undefined;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const first = useRef({ input, fallback });
  useEffect(() => {
    const container = ref.current;
    if (!container) return;
    const dimensions = () => ({ width: container.clientWidth, maxHeight: viewMaxHeight });
    const view = mountMcpApp({
      container,
      server: {
        callTool: ({ name, arguments: given }) =>
          invoke<McpCallToolResult>("apps_view_call", {
            connection: opened.connection,
            name,
            arguments: given ?? {},
          }),
        readResource: ({ uri }) =>
          invoke<McpReadResourceResult>("apps_view_read", { connection: opened.connection, uri }),
      },
      resource: { uri: opened.uri, html: opened.html, meta: opened.meta ?? {} },
      tool: opened.tool,
      toolInput: first.current.input,
      toolResult: opened.result ?? first.current.fallback,
      title: opened.tool.title ?? opened.tool.name,
      sandbox: { url: opened.sandbox },
      hostInfo: { name: "Misty", version: "1" },
      hostContext: {
        ...hostTheme(),
        platform: "desktop",
        locale: navigator.language,
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
        containerDimensions: dimensions(),
      },
      onOpenLink: (url) => openExternalLink(url),
    });
    const sized = new ResizeObserver(() =>
      view.setHostContext({ containerDimensions: dimensions() }),
    );
    sized.observe(container);
    const themed = new MutationObserver(() => view.setHostContext(hostTheme()));
    themed.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["style", "data-theme-mode"],
    });
    return () => {
      sized.disconnect();
      themed.disconnect();
      void view.close("The step was closed.");
    };
  }, [opened]);
  return (
    <Surface
      tone="none"
      edge={opened.meta?.prefersBorder ? "hairline" : "none"}
      radius="lg"
      className="w-full overflow-hidden"
    >
      <div ref={ref} className="w-full" />
    </Surface>
  );
}

export function ConnectedAppView({ args, result }: { args: unknown; result: unknown }) {
  const call = viewCallOf(args);
  const key = call ? JSON.stringify(call) : "";
  const [state, setState] = useState<ViewState>({ status: "loading" });
  useEffect(() => {
    if (!key) return;
    let live = true;
    invoke<ViewOpened | null>("apps_view_open", JSON.parse(key) as Record<string, unknown>)
      .then((opened) => {
        if (live) setState(opened ? { status: "ready", opened } : { status: "none" });
      })
      .catch((cause: unknown) => {
        if (live) setState({ status: "error", message: messageOf(cause) });
      });
    return () => {
      live = false;
    };
  }, [key]);
  if (!call || state.status === "none") return null;
  if (state.status === "loading") return <PaneLoading inline label="Opening the app's view" />;
  if (state.status === "error") {
    return (
      <Text wrap size="meta" tone="muted" role="alert">
        {state.message}
      </Text>
    );
  }
  return <AppViewFrame opened={state.opened} input={call.arguments} fallback={resultOf(result)} />;
}
