import type { PluginCapabilityKind } from "@plugin-protocol/plugins/capabilities/plugin-capabilities";
import type {
  PluginHostCallOutcome,
  PluginSurface,
} from "@plugin-protocol/plugins/frames/plugin-protocol";
import type { PluginJsonValue } from "@plugin-protocol/plugins/workers/plugin-host-api";

export interface PluginWorkspaceContext {
  workspaceId?: string;
  branch: string;
  displayName: string;
  terminals: Array<{ id: string; title?: string }>;
}

export interface PluginWorkspaceRow {
  id: string;
  kind: "worktree" | "folder";
  name: string;
  project?: string | null;
  projectId?: string | null;
  path: string;
  branch: string | null;
  hostId: string | null;
  status?: {
    state: "working" | "permission" | "done" | "active" | "inactive";
    unread: boolean;
    terminalCount: number;
    lastActivityAt: number | null;
  };
}

export interface PluginProjectRow {
  id: string;
  name: string;
  kind: "git" | "folder";
  hostId: string | null;
  path: string;
  hidden?: boolean;
}

export interface PluginAgentRow {
  terminalId: string | null;
  title: string | null;
  agent: string | null;
  state: "working" | "blocked" | "waiting" | "done";
  stateStartedAt: number;
  sessionId?: string | null;
  task?: { title: string } | null;
}

export interface PluginAgentSessionRow {
  sessionId: string;
  agent: string;
  title: string;
  workspaceId: string | null;
  hostId: string;
  branch: string | null;
  createdAt: number | null;
  updatedAt: number;
  messageCount: number;
  totalTokens: number;
  running: boolean;
}

export interface PluginEditorTypographyResult {
  fontFamily: string;
  cssFontFamily: string;
  fontSize: number;
  fontWeight: string;
  lineHeight: number;
  fontLigatures: boolean;
  wordWrap: "on" | "off";
  minimap: boolean;
}

export interface PluginHostServices {
  confirm(message: string): Promise<boolean>;
  notify(title: string, body?: string): void;
  openExternal(url: string): Promise<void>;
  saveAs(
    suggestedName: string | undefined,
    data: string | Uint8Array,
  ): Promise<"saved" | "cancelled">;

  storageRead(installId: string): Record<string, PluginJsonValue>;
  storageWrite(installId: string, next: Record<string, PluginJsonValue>): void;
  settingsRead(installId: string): Record<string, PluginJsonValue>;
  settingsWrite(installId: string, next: Record<string, PluginJsonValue>): void;

  secretGet(
    installId: string,
    key: string,
  ): Promise<{ value: string | null; protection: "os-keyring" | "unavailable" }>;
  secretSet(
    installId: string,
    key: string,
    value: string,
  ): Promise<{ protection: "os-keyring" | "unavailable" }>;
  secretDelete(installId: string, key: string): Promise<void>;
  secretProtection(installId: string): Promise<"os-keyring" | "unavailable">;

  readEditorTypography(): PluginEditorTypographyResult;
  readAppearance(): Promise<{ revision: string }>;
  applyAppearance(input: {
    installId: string;
    expectedRevision: string;
    app: string;
    terminal: string;
  }): Promise<
    | {
        ok: true;
        revision: string;
        themeId: `plugin:${string}`;
        mode: "dark" | "light";
        delivery: "published";
      }
    | { ok: false; code: "conflict" | "action_failed"; error: string }
  >;

  invokePluginWorker(
    installId: string,
    name: string,
    input: PluginJsonValue | undefined,
    timeoutMs: number | undefined,
  ): Promise<PluginJsonValue>;
  runCommandAction(action: string): Promise<boolean>;

  readWorkspaceContext(): Promise<PluginWorkspaceContext | null>;
  listWorkspaces(includeStatus: boolean): Promise<{
    workspaces: PluginWorkspaceRow[];
    truncated: boolean;
    statusTruncated?: boolean;
  }>;
  listProjects(): Promise<{ projects: PluginProjectRow[]; truncated: boolean }>;
  openWorkspace(workspaceId: string): Promise<boolean>;
  renameWorkspace(workspaceId: string, name: string): Promise<string>;
  createWorkspace(input: {
    projectId: string;
    hostId?: string;
    name?: string;
    baseBranch?: string;
    agent?: string;
    prompt?: string;
    setup?: "skip";
    open?: boolean;
  }): Promise<{ workspaceId: string; terminalId?: string }>;
  setProjectHidden(
    projectId: string,
    hostId: string | undefined,
    hidden: boolean,
  ): Promise<{ hostId: string; hidden: boolean }>;
  openEditorFile(workspaceId: string, path: string): Promise<boolean>;

  listTerminals(workspaceId: string): Promise<{
    terminals: Array<{ id: string; title?: string }>;
    truncated: boolean;
  }>;
  createTerminal(input: {
    workspaceId: string;
    title?: string;
    command?: string;
  }): Promise<{ terminalId: string }>;
  sendTerminalText(terminalId: string, text: string, enter: boolean): Promise<boolean>;
  readTerminal(
    terminalId: string,
    maxLines: number,
  ): Promise<{ lines: string[]; truncated: boolean }>;
  focusTerminal(terminalId: string): Promise<boolean>;
  closeTerminal(terminalId: string): Promise<boolean>;

  listAgents(workspaceId?: string): Promise<PluginAgentRow[]>;
  launchAgent(input: {
    workspaceId: string;
    agent: string;
    prompt?: string;
  }): Promise<{ terminalId: string }>;
  resumeAgent(input: {
    workspaceId: string;
    agent: string;
    sessionId: string;
  }): Promise<{ terminalId: string; started: boolean }>;
  listAgentSessions(
    workspaceId: string | undefined,
    limit: number,
  ): Promise<{ sessions: PluginAgentSessionRow[]; truncated: boolean }>;
}

export interface PluginHostContext {
  installId: string;
  pluginName: string;
  frameId?: string;
  surface: PluginSurface;
  userActivation: boolean;
  hasCapability(cap: PluginCapabilityKind): boolean;
  services: PluginHostServices;
}

export type PluginHostHandler = (
  params: unknown,
  ctx: PluginHostContext,
) => Promise<PluginHostCallOutcome> | PluginHostCallOutcome;
