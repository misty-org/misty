import { readSavedTurn, type ConversationTurn } from "@misty/agent-kit/conversation/savedTurns";
import { engineName } from "@misty/agent-kit/engines/engineNames";
import { hasTauriInternals } from "@shared/platform/tauri";
import { invoke } from "./invoke";

export type CliSessionEngine = "claude" | "codex" | "gemini" | "opencode" | "cursor" | "cline";

export interface DiscoveredAgentProject {
  path: string;
  name: string;
  sources: string[];
  isGit: boolean;
  currentBranch?: string;
  remoteUrl?: string;
  instructionFiles: string[];
  worktreeCount: number;
  folderLinked: boolean;
  lastSeenMs: number;
}

export interface AgentProjectsDiscoverResponse {
  projects: DiscoveredAgentProject[];
  warnings: string[];
  passiveCount: number;
}

export interface DiscoveredCliSession {
  engine: CliSessionEngine;
  sessionId: string;
  relativePath: string;
  folder: string;
  folderName: string;
  folderExists: boolean;
  folderLinked: boolean;
  isGit: boolean;
  /** The main checkout of its repository. */
  repository?: string;
  title: string;
  firstPrompt: string;
  turnCount: number;
  messageCount: number;
  createdAtMs: number;
  updatedAtMs: number;
  model?: string;
  alreadyImported: boolean;
  existingConversationId?: string;
}

export interface SessionDiscoverResponse {
  sessions: DiscoveredCliSession[];
  warnings: string[];
}

export interface ImportSessionItem {
  engine: CliSessionEngine;
  sessionId: string;
  relativePath: string;
  targetFolder?: string;
  workspaceId?: string;
  title?: string;
}

export interface ImportedSessionResult {
  ok: boolean;
  engine: string;
  sessionId: string;
  conversationId?: string;
  title: string;
  folder: string;
  turnCount: number;
  createdAtMs: number;
  updatedAtMs: number;
  alreadyExisted: boolean;
  resumableNativeSession: boolean;
  turns: string[];
  hasOlder: boolean;
  error?: string;
}

export type SetupKind = "skill" | "instructions" | "mcp";

/** A skill, instructions or an MCP address another agent tool has. Never with a key in it. */
export interface SetupItem {
  id: string;
  kind: SetupKind;
  /** The tool it comes from, by its name. */
  tool: string;
  name: string;
  description: string;
  status: "ready" | "already" | "blocked";
  note?: string;
}

export interface SetupPreview {
  items: SetupItem[];
  /** The agents instructions and MCP servers can go to. Skills go to Misty, for all of them. */
  targets: { id: string; name: string }[];
  target?: string;
  warnings: string[];
}

export interface SetupResult {
  id: string;
  kind: SetupKind;
  name: string;
  ok: boolean;
  error?: string;
}

export interface ImportSummary {
  id: string;
  at: number;
  chats: number;
  skills: number;
  instructions: number;
  servers: number;
}

export interface ImportUndone {
  chats: string[];
  folders: { path: string; allowed: boolean }[];
  removed: number;
  left: { name: string; why: string }[];
}

export interface ImportSessionsResponse {
  results: ImportedSessionResult[];
  importedCount: number;
  skippedCount: number;
  failedCount: number;
}

export interface CliSessionFolderGroup {
  key: string;
  folder: string;
  folderName: string;
  folderExists: boolean;
  folderLinked: boolean;
  isGit: boolean;
  sessions: DiscoveredCliSession[];
}

export const cliSessionKey = (session: Pick<DiscoveredCliSession, "engine" | "sessionId">) =>
  `${session.engine}:${session.sessionId}`;

export function cliEngineDisplayName(engine: string): string {
  return engineName(engine);
}

/** The project a session belongs to: its repository, also when it worked in a worktree of it. */
export const projectOf = (session: Pick<DiscoveredCliSession, "repository" | "folder">) =>
  session.repository || session.folder;

const lastPart = (path: string) => path.split(/[\\/]/).filter(Boolean).at(-1) ?? "";

export function groupDiscoveredSessions(
  sessions: readonly DiscoveredCliSession[],
): CliSessionFolderGroup[] {
  const byFolder = new Map<string, CliSessionFolderGroup>();
  for (const session of sessions) {
    const project = projectOf(session);
    const key = project || "__unknown_folder__";
    const existing = byFolder.get(key);
    if (existing) {
      existing.sessions.push(session);
      existing.folderExists = existing.folderExists || session.folderExists;
      existing.folderLinked = existing.folderLinked || session.folderLinked;
      existing.isGit = existing.isGit || session.isGit;
    } else {
      byFolder.set(key, {
        key,
        folder: project,
        folderName: lastPart(project) || session.folderName || "Unknown folder",
        folderExists: session.folderExists,
        folderLinked: session.folderLinked,
        isGit: session.isGit,
        sessions: [session],
      });
    }
  }
  return [...byFolder.values()].sort((a, b) => {
    const latestA = a.sessions[0]?.updatedAtMs ?? 0;
    const latestB = b.sessions[0]?.updatedAtMs ?? 0;
    return latestB - latestA || a.folderName.localeCompare(b.folderName);
  });
}

export function parseImportedTurnDocuments(documents: readonly string[]): ConversationTurn[] {
  const out: ConversationTurn[] = [];
  for (const raw of documents) {
    try {
      const parsed = readSavedTurn(JSON.parse(raw));
      if (parsed) out.push(parsed);
    } catch {
      // Skip malformed entries safely.
    }
  }
  return out;
}

export async function discoverAgentProjects(options?: {
  account?: string;
  rootFolder?: string;
}): Promise<AgentProjectsDiscoverResponse> {
  if (!hasTauriInternals()) {
    return { projects: [], warnings: [], passiveCount: 0 };
  }
  return invoke<AgentProjectsDiscoverResponse>("agent_projects_discover", {
    account: options?.account ?? null,
    rootFolder: options?.rootFolder ?? null,
  });
}

export async function discoverCliSessions(options?: {
  account?: string;
  engines?: CliSessionEngine[];
  limit?: number;
}): Promise<SessionDiscoverResponse> {
  if (!hasTauriInternals()) {
    return { sessions: [], warnings: [] };
  }
  return invoke<SessionDiscoverResponse>("agent_sessions_discover", {
    account: options?.account ?? null,
    engines: options?.engines ?? null,
    limit: options?.limit ?? null,
  });
}

export async function importCliSessions(request: {
  account?: string;
  /** Joins chats and settings brought in together, so they are undone together. */
  importId: string;
  items: ImportSessionItem[];
}): Promise<ImportSessionsResponse> {
  if (!hasTauriInternals()) {
    throw new Error("Session import is only available in Misty Desktop.");
  }
  return invoke<ImportSessionsResponse>("agent_sessions_import", {
    request: {
      account: request.account ?? null,
      importId: request.importId,
      items: request.items.map((item) => ({
        engine: item.engine,
        sessionId: item.sessionId,
        relativePath: item.relativePath,
        targetFolder: item.targetFolder ?? null,
        workspaceId: item.workspaceId ?? null,
        title: item.title ?? null,
      })),
    },
  });
}

export async function previewSetupImport(options: {
  account?: string;
  target?: string;
}): Promise<SetupPreview> {
  if (!hasTauriInternals()) return { items: [], targets: [], warnings: [] };
  return invoke<SetupPreview>("agent_setup_preview", {
    account: options.account ?? null,
    target: options.target ?? null,
  });
}

export async function importSetup(request: {
  account?: string;
  importId: string;
  target?: string;
  items: string[];
}): Promise<SetupResult[]> {
  return invoke<SetupResult[]>("agent_setup_import", {
    request: {
      account: request.account ?? null,
      importId: request.importId,
      target: request.target ?? null,
      items: request.items,
    },
  });
}

/** Imports that can still be undone, newest first. */
export async function listImports(account?: string): Promise<ImportSummary[]> {
  if (!hasTauriInternals()) return [];
  return invoke<ImportSummary[]>("agent_imports_list", { account: account ?? null });
}

export async function rememberImportFolders(
  account: string | undefined,
  importId: string,
  folders: { path: string; allowed: boolean }[],
): Promise<void> {
  if (!folders.length) return;
  await invoke<void>("agent_import_folders", { account: account ?? null, importId, folders });
}

export async function undoImport(account: string | undefined, importId: string) {
  return invoke<ImportUndone>("agent_import_undo", { account: account ?? null, importId });
}
