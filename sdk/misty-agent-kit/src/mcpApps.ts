export const MCP_APPS_PROTOCOL_VERSION = "2026-01-26";
export type McpAppDisplayMode = "inline" | "fullscreen" | "pip";

interface McpAppCsp {
  connectDomains?: string[];
  resourceDomains?: string[];
  frameDomains?: string[];
  baseUriDomains?: string[];
}

interface McpAppPermissions {
  camera?: object;
  microphone?: object;
  geolocation?: object;
  clipboardWrite?: object;
}

export interface McpAppResourceMeta {
  csp?: McpAppCsp;
  permissions?: McpAppPermissions;
  domain?: string;
  prefersBorder?: boolean;
}

export interface McpAppTool {
  name: string;
  title?: string;
  description?: string;
  inputSchema?: unknown;
  annotations?: Record<string, unknown>;
  _meta?: Record<string, unknown>;
  [key: string]: unknown;
}

interface McpContent {
  type: string;
  [key: string]: unknown;
}

export interface McpCallToolResult {
  content?: McpContent[];
  structuredContent?: Record<string, unknown>;
  isError?: boolean;
  _meta?: Record<string, unknown>;
  [key: string]: unknown;
}

interface McpResourceContents {
  uri: string;
  mimeType?: string;
  text?: string;
  blob?: string;
  _meta?: Record<string, unknown>;
}

export interface McpReadResourceResult {
  contents: McpResourceContents[];
  [key: string]: unknown;
}

export interface McpAppsServer {
  callTool(params: {
    name: string;
    arguments?: Record<string, unknown>;
  }): Promise<McpCallToolResult>;
  readResource(params: { uri: string }): Promise<McpReadResourceResult>;
}

export interface McpAppResource {
  uri: string;
  html: string;
  meta: McpAppResourceMeta;
}

interface McpAppContainerDimensions {
  height?: number;
  maxHeight?: number;
  width?: number;
  maxWidth?: number;
}

export interface McpAppHostContext {
  toolInfo?: { id?: string | number; tool: McpAppTool };
  theme?: "light" | "dark";
  styles?: { variables?: Record<string, string | undefined>; css?: { fonts?: string } };
  displayMode?: McpAppDisplayMode;
  availableDisplayModes?: McpAppDisplayMode[];
  containerDimensions?: McpAppContainerDimensions;
  locale?: string;
  timeZone?: string;
  userAgent?: string;
  platform?: "web" | "desktop" | "mobile";
  deviceCapabilities?: { touch?: boolean; hover?: boolean };
  safeAreaInsets?: { top: number; right: number; bottom: number; left: number };
  [key: string]: unknown;
}

interface McpAppMessage {
  role: string;
  content: unknown;
}

interface McpAppModelContext {
  content?: McpContent[];
  structuredContent?: Record<string, unknown>;
}

interface McpAppLog {
  level?: string;
  logger?: string;
  data?: unknown;
}

export interface McpAppOptions {
  container: HTMLElement;
  server: McpAppsServer;
  resource: McpAppResource;
  tool?: McpAppTool;
  toolInput?: Record<string, unknown>;
  toolResult?: McpCallToolResult;
  title?: string;
  sandbox?: { url: string };
  grant?: McpAppPermissions;
  hostInfo?: { name: string; version: string };
  hostContext?: McpAppHostContext;
  allowTool?: (name: string) => boolean | Promise<boolean>;
  onOpenLink?: (url: string) => void | Promise<void>;
  onMessage?: (message: McpAppMessage) => void | Promise<void>;
  onModelContext?: (context: McpAppModelContext) => void | Promise<void>;
  onDisplayMode?: (mode: McpAppDisplayMode) => McpAppDisplayMode | Promise<McpAppDisplayMode>;
  onLog?: (entry: McpAppLog) => void;
  onSize?: (size: { width?: number; height?: number }) => void;
  onError?: (error: Error) => void;
}

export interface McpAppView {
  readonly frame: HTMLIFrameElement;
  readonly ready: Promise<void>;
  toolInput(args: Record<string, unknown>): void;
  toolInputPartial(args: Record<string, unknown>): void;
  toolResult(result: McpCallToolResult): void;
  toolCancelled(reason?: string): void;
  setHostContext(change: Partial<McpAppHostContext>): void;
  close(reason?: string): Promise<void>;
}

const NOT_FOUND = -32601;
const INVALID = -32602;
const FAILED = -32000;
const TEARDOWN_WAIT_MS = 3000;
const PROXY_READY = "ui/notifications/sandbox-proxy-ready";
const RESOURCE_READY = "ui/notifications/sandbox-resource-ready";

const permissionFeatures: Record<keyof McpAppPermissions, string> = {
  camera: "camera",
  microphone: "microphone",
  geolocation: "geolocation",
  clipboardWrite: "clipboard-write",
};

class McpAppError extends Error {
  constructor(
    readonly code: number,
    message: string,
  ) {
    super(message);
  }
}

const record = (value: unknown): Record<string, unknown> | undefined =>
  value && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;

const sourcePattern = /^[a-z][a-z0-9+.-]*:\/\/[a-z0-9*.-]+(?::(?:\d{1,5}|\*))?(?:\/[^\s;,'"]*)?$/i;

const sources = (domains: string[] | undefined): string[] =>
  (Array.isArray(domains) ? domains : []).filter(
    (domain): domain is string => typeof domain === "string" && sourcePattern.test(domain),
  );

export function mcpAppCsp(csp?: McpAppCsp): string {
  const resources = sources(csp?.resourceDomains).join(" ");
  const connect = sources(csp?.connectDomains).join(" ") || "'none'";
  const frames = sources(csp?.frameDomains).join(" ") || "'none'";
  const base = sources(csp?.baseUriDomains).join(" ") || "'self'";
  const and = resources ? ` ${resources}` : "";
  return [
    "default-src 'none'",
    `script-src 'self' 'unsafe-inline'${and}`,
    `style-src 'self' 'unsafe-inline'${and}`,
    `img-src 'self' data:${and}`,
    `font-src 'self' data:${and}`,
    `media-src 'self' data:${and}`,
    `connect-src ${connect}`,
    `frame-src ${frames}`,
    `base-uri ${base}`,
    "object-src 'none'",
  ].join("; ");
}

export function grantedPermissions(
  declared: McpAppPermissions | undefined,
  grant: McpAppPermissions | undefined,
): McpAppPermissions {
  const granted: McpAppPermissions = {};
  for (const key of Object.keys(permissionFeatures) as (keyof McpAppPermissions)[]) {
    if (declared?.[key] && grant?.[key]) granted[key] = {};
  }
  return granted;
}

export function mcpAppAllow(permissions: McpAppPermissions | undefined): string {
  return (Object.keys(permissionFeatures) as (keyof McpAppPermissions)[])
    .filter((key) => permissions?.[key])
    .map((key) => permissionFeatures[key])
    .join("; ");
}

function withPolicy(html: string, policy: string): string {
  const tag = `<meta http-equiv="Content-Security-Policy" content="${policy.replace(/"/g, "&quot;")}">`;
  const head = /<head(\s[^>]*)?>/i.exec(html);
  if (head)
    return (
      html.slice(0, head.index + head[0].length) + tag + html.slice(head.index + head[0].length)
    );
  const root = /<html(\s[^>]*)?>/i.exec(html);
  if (root)
    return `${html.slice(0, root.index + root[0].length)}<head>${tag}</head>${html.slice(root.index + root[0].length)}`;
  return tag + html;
}

function failureOf(error: unknown): { code: number; message: string } {
  if (error instanceof McpAppError) return { code: error.code, message: error.message };
  const message = record(error)?.message;
  return { code: FAILED, message: typeof message === "string" ? message : String(error) };
}

const errorOf = (cause: unknown): Error =>
  cause instanceof Error ? cause : new Error(failureOf(cause).message);

const webLink = (value: unknown): value is string => {
  if (typeof value !== "string") return false;
  try {
    const url = new URL(value);
    return url.protocol === "https:" || url.protocol === "http:" || url.protocol === "mailto:";
  } catch {
    return false;
  }
};

interface Wire {
  jsonrpc?: unknown;
  id?: unknown;
  method?: unknown;
  params?: unknown;
  result?: unknown;
  error?: unknown;
}

export function mountMcpApp(options: McpAppOptions): McpAppView {
  const { container, server, resource } = options;
  const doc = container.ownerDocument;
  const win = doc.defaultView ?? window;
  const frame = doc.createElement("iframe");
  const proxied = options.sandbox?.url;
  const proxyUrl = proxied ? new URL(proxied, win.location.href) : undefined;
  const target = proxyUrl ? `${proxyUrl.protocol}//${proxyUrl.host}` : "*";
  const granted = grantedPermissions(resource.meta.permissions, options.grant);
  const allow = mcpAppAllow(granted);
  let context: McpAppHostContext = {
    displayMode: "inline",
    availableDisplayModes: ["inline"],
    ...options.hostContext,
    ...(options.tool && !options.hostContext?.toolInfo ? { toolInfo: { tool: options.tool } } : {}),
  };
  let answered = false;
  let initialized = false;
  let closed = false;
  let sentResource = false;
  let inputSent = false;
  let nextId = 1;
  const queue: Wire[] = [];
  const pending = new Map<
    number,
    { resolve: (value: unknown) => void; reject: (error: Error) => void }
  >();
  let markReady: () => void = () => undefined;
  const ready = new Promise<void>((resolve) => {
    markReady = resolve;
  });

  frame.title = options.title ?? resource.uri;
  frame.style.display = "block";
  frame.style.width = "100%";
  frame.style.border = "0";
  frame.style.background = "transparent";
  if (proxied) {
    frame.setAttribute("sandbox", "allow-scripts allow-same-origin allow-forms");
  } else {
    frame.setAttribute("sandbox", "allow-scripts allow-forms");
    if (allow) frame.setAttribute("allow", allow);
  }

  const fixedHeight = () => context.containerDimensions?.height;
  const applyDimensions = () => {
    const fixed = fixedHeight();
    if (fixed !== undefined) frame.style.height = `${fixed}px`;
    const most = context.containerDimensions?.maxHeight;
    frame.style.maxHeight = most !== undefined ? `${most}px` : "";
  };
  applyDimensions();

  const post = (message: Wire) => {
    if (closed) return;
    frame.contentWindow?.postMessage({ jsonrpc: "2.0", ...message }, target);
  };
  const notify = (method: string, params: unknown) => {
    if (closed) return;
    if (initialized) post({ method, params });
    else queue.push({ method, params });
  };
  const request = (method: string, params: unknown) =>
    new Promise<unknown>((resolve, reject) => {
      const id = nextId++;
      pending.set(id, { resolve, reject });
      post({ id, method, params });
    });

  const hostCapabilities = () => ({
    serverTools: {},
    serverResources: {},
    logging: {},
    ...(options.onOpenLink ? { openLinks: {} } : {}),
    sandbox: { permissions: granted, csp: resource.meta.csp ?? {} },
  });

  const optional = async <T>(handler: ((value: T) => unknown) | undefined, value: T) => {
    if (!handler) throw new McpAppError(NOT_FOUND, "Misty doesn't offer this here.");
    await handler(value);
    return {};
  };

  const handle = async (method: string, params: Record<string, unknown>): Promise<unknown> => {
    switch (method) {
      case "ui/initialize":
        answered = true;
        return {
          protocolVersion: MCP_APPS_PROTOCOL_VERSION,
          hostCapabilities: hostCapabilities(),
          hostInfo: options.hostInfo ?? { name: "Misty", version: "1" },
          hostContext: context,
        };
      case "ping":
        return {};
      case "tools/call": {
        const name = params.name;
        if (typeof name !== "string" || !name)
          throw new McpAppError(INVALID, "A tool call needs the tool's name.");
        if (options.allowTool && !(await options.allowTool(name)))
          throw new McpAppError(FAILED, `This view can't call ${name}.`);
        return server.callTool({ name, arguments: record(params.arguments) ?? {} });
      }
      case "resources/read": {
        const uri = params.uri;
        if (typeof uri !== "string" || !uri)
          throw new McpAppError(INVALID, "A read needs the resource's uri.");
        return server.readResource({ uri });
      }
      case "ui/open-link": {
        const url = params.url;
        if (!webLink(url)) throw new McpAppError(INVALID, "That link can't be opened.");
        return optional(options.onOpenLink, url);
      }
      case "ui/message":
        return optional(options.onMessage, {
          role: String(params.role ?? "user"),
          content: params.content,
        });
      case "ui/update-model-context":
        return optional(options.onModelContext, params as McpAppModelContext);
      case "ui/request-display-mode": {
        const asked = params.mode;
        if (asked !== "inline" && asked !== "fullscreen" && asked !== "pip")
          throw new McpAppError(INVALID, "That display mode doesn't exist.");
        const mode = options.onDisplayMode
          ? await options.onDisplayMode(asked)
          : (context.displayMode ?? "inline");
        if (mode !== context.displayMode) view.setHostContext({ displayMode: mode });
        return { mode };
      }
      default:
        throw new McpAppError(NOT_FOUND, `${method} isn't supported.`);
    }
  };

  const answer = async (id: unknown, method: string, params: Record<string, unknown>) => {
    try {
      post({ id, result: await handle(method, params) });
    } catch (cause) {
      post({ id, error: failureOf(cause) });
    }
  };

  const sized = (params: Record<string, unknown>) => {
    const height =
      typeof params.height === "number" && Number.isFinite(params.height)
        ? params.height
        : undefined;
    const width =
      typeof params.width === "number" && Number.isFinite(params.width) ? params.width : undefined;
    if (height !== undefined && fixedHeight() === undefined)
      frame.style.height = `${Math.max(0, Math.ceil(height))}px`;
    options.onSize?.({
      ...(width !== undefined ? { width } : {}),
      ...(height !== undefined ? { height } : {}),
    });
  };

  const heard = (method: string, params: Record<string, unknown>) => {
    switch (method) {
      case "ui/notifications/initialized":
        if (initialized) return;
        initialized = true;
        for (const message of queue.splice(0)) post(message);
        markReady();
        return;
      case "ui/notifications/size-changed":
        sized(params);
        return;
      case "notifications/message":
        options.onLog?.(params as McpAppLog);
        return;
      default:
        return;
    }
  };

  const settle = (message: Wire) => {
    if (typeof message.id !== "number") return;
    const waiting = pending.get(message.id);
    if (!waiting) return;
    pending.delete(message.id);
    if (message.error !== undefined) waiting.reject(new Error(failureOf(message.error).message));
    else waiting.resolve(message.result);
  };

  const listener = (event: MessageEvent) => {
    if (closed || event.source !== frame.contentWindow) return;
    if (proxied && event.origin !== target) return;
    const message = record(event.data) as Wire | undefined;
    if (!message || message.jsonrpc !== "2.0") return;
    if (typeof message.method === "string") {
      const params = record(message.params) ?? {};
      if (message.method === PROXY_READY) {
        if (!proxied || sentResource) return;
        sentResource = true;
        post({
          method: RESOURCE_READY,
          params: { html: resource.html, csp: resource.meta.csp ?? {}, permissions: granted },
        });
        return;
      }
      if (message.method.startsWith("ui/notifications/sandbox-")) return;
      if (message.id !== undefined && message.id !== null)
        void answer(message.id, message.method, params);
      else {
        try {
          heard(message.method, params);
        } catch (cause) {
          options.onError?.(errorOf(cause));
        }
      }
      return;
    }
    settle(message);
  };
  win.addEventListener("message", listener);

  const view: McpAppView = {
    frame,
    ready,
    toolInput(args) {
      inputSent = true;
      notify("ui/notifications/tool-input", { arguments: args });
    },
    toolInputPartial(args) {
      if (inputSent) return;
      notify("ui/notifications/tool-input-partial", { arguments: args });
    },
    toolResult(result) {
      if (!inputSent) view.toolInput({});
      notify("ui/notifications/tool-result", result);
    },
    toolCancelled(reason) {
      notify("ui/notifications/tool-cancelled", { reason: reason ?? "" });
    },
    setHostContext(change) {
      context = { ...context, ...change };
      applyDimensions();
      if (answered) notify("ui/notifications/host-context-changed", change);
    },
    async close(reason) {
      if (closed) return;
      if (initialized) {
        let timer: ReturnType<typeof setTimeout> | undefined;
        await Promise.race([
          request("ui/resource-teardown", { reason: reason ?? "" }).catch(() => undefined),
          new Promise<void>((resolve) => {
            timer = setTimeout(resolve, TEARDOWN_WAIT_MS);
          }),
        ]);
        if (timer !== undefined) clearTimeout(timer);
      }
      closed = true;
      win.removeEventListener("message", listener);
      for (const waiting of pending.values()) waiting.reject(new Error("The view closed."));
      pending.clear();
      queue.length = 0;
      frame.remove();
    },
  };

  if (options.toolInput) view.toolInput(options.toolInput);
  if (options.toolResult) view.toolResult(options.toolResult);
  if (proxied) frame.src = proxied;
  else frame.srcdoc = withPolicy(resource.html, mcpAppCsp(resource.meta.csp));
  container.appendChild(frame);
  return view;
}
