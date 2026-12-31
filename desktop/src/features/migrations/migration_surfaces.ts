import { create } from "zustand";
import { createDeviceSetting } from "@/shared/lib/device_setting";

export type MigrationSurface =
  | "agents"
  | "tasks"
  | "automations"
  | "calendar"
  | "library"
  | "browser"
  | "social";

export interface MigrationSurfaceSpec {
  id: MigrationSurface;
  label: string;
  scope: "personal" | "space";
  marks: readonly string[];
  cardTitle: string;
  cardDescription: string;
  ctaLabel: string;
  dialogTitle: string;
  commandTitle: string;
  keywords: readonly string[];
}

export const MIGRATION_SURFACE_ORDER: readonly MigrationSurface[] = [
  "agents",
  "tasks",
  "automations",
  "calendar",
  "library",
  "browser",
  "social",
];

export const MIGRATION_SURFACES: Record<MigrationSurface, MigrationSurfaceSpec> = {
  agents: {
    id: "agents",
    label: "Agents & Build",
    scope: "personal",
    marks: [
      "cursor",
      "claude-color",
      "codex",
      "vscode",
      "windsurf",
      "zed",
      "jetbrains",
      "opencode",
      "gemini",
      "cline",
    ],
    cardTitle: "Bring your projects to Misty",
    cardDescription: "Import local repositories, sessions, skills, and rules from other agent tools.",
    ctaLabel: "Import projects",
    dialogTitle: "Import projects & agents",
    commandTitle: "Import projects & agents",
    keywords: [
      "import",
      "migrate",
      "cursor",
      "claude",
      "codex",
      "vscode",
      "windsurf",
      "zed",
      "jetbrains",
      "opencode",
      "gemini",
      "cline",
      "projects",
      "sessions",
    ],
  },
  tasks: {
    id: "tasks",
    label: "Tasks",
    scope: "space",
    marks: ["linear", "jira", "github", "gitlab", "trello", "asana", "notion", "todoist"],
    cardTitle: "Bring your tasks to Misty",
    cardDescription: "Import issues from Linear, Jira, GitHub, GitLab, Trello, Asana, or CSV.",
    ctaLabel: "Import tasks",
    dialogTitle: "Import tasks",
    commandTitle: "Import tasks",
    keywords: [
      "import",
      "migrate",
      "tasks",
      "issues",
      "linear",
      "jira",
      "github",
      "gitlab",
      "trello",
      "asana",
      "notion",
      "todoist",
      "csv",
    ],
  },
  automations: {
    id: "automations",
    label: "Automations",
    scope: "personal",
    marks: ["n8n", "zapier", "make", "github"],
    cardTitle: "Bring your workflows to Misty",
    cardDescription: "Convert n8n, Make, Zapier, GitHub Actions, or local schedules into drafts.",
    ctaLabel: "Import automations",
    dialogTitle: "Import automations",
    commandTitle: "Import automations",
    keywords: [
      "import",
      "migrate",
      "automations",
      "workflows",
      "n8n",
      "zapier",
      "make",
      "crontab",
      "launchd",
      "github actions",
      "schedules",
    ],
  },
  calendar: {
    id: "calendar",
    label: "Calendar",
    scope: "personal",
    marks: ["google-calendar", "apple-calendar", "outlook"],
    cardTitle: "Bring your calendar to Misty",
    cardDescription: "Import .ics files, subscribe to read-only feeds, or copy from Apple Calendar.",
    ctaLabel: "Import calendar",
    dialogTitle: "Import calendar",
    commandTitle: "Import calendar",
    keywords: ["import", "migrate", "calendar", "ics", "ical", "google calendar", "apple calendar"],
  },
  library: {
    id: "library",
    label: "Library",
    scope: "space",
    marks: ["notion", "obsidian", "google-docs", "microsoft-word"],
    cardTitle: "Bring your notes to Misty",
    cardDescription: "Import an Obsidian vault, Notion export, or local Markdown and Office files.",
    ctaLabel: "Import to Library",
    dialogTitle: "Import to Library",
    commandTitle: "Import to Library",
    keywords: [
      "import",
      "migrate",
      "library",
      "notes",
      "docs",
      "notion",
      "obsidian",
      "markdown",
      "wikilinks",
    ],
  },
  browser: {
    id: "browser",
    label: "Browser",
    scope: "personal",
    marks: ["arc", "chrome", "brave", "microsoft-edge", "safari", "firefox"],
    cardTitle: "Bring your browser to Misty",
    cardDescription: "Import bookmarks, extensions, history, or local cookies without passwords.",
    ctaLabel: "Import browser",
    dialogTitle: "Import browser profile",
    commandTitle: "Import browser profile",
    keywords: [
      "import",
      "migrate",
      "browser",
      "bookmarks",
      "extensions",
      "history",
      "cookies",
      "chrome",
      "arc",
      "brave",
      "edge",
      "safari",
      "firefox",
    ],
  },
  social: {
    id: "social",
    label: "Social",
    scope: "space",
    marks: ["slack", "discord"],
    cardTitle: "Bring your channels to Misty",
    cardDescription: "Import channel history and threads from Slack or Discord workspace exports.",
    ctaLabel: "Import channels",
    dialogTitle: "Import channels",
    commandTitle: "Import channels",
    keywords: ["import", "migrate", "social", "channels", "slack", "discord", "messages", "chat"],
  },
};

export type DismissedMigrationCards = Partial<Record<MigrationSurface, boolean>>;

const VALID_SURFACES = new Set<string>(MIGRATION_SURFACE_ORDER);

export const useMigrationCardsStore = createDeviceSetting<DismissedMigrationCards>({
  scope: "shell.migration-cards.v1",
  defaults: {},
  normalize: (raw) => {
    if (!raw || typeof raw !== "object" || Array.isArray(raw)) return {};
    const out: DismissedMigrationCards = {};
    for (const [key, value] of Object.entries(raw)) {
      if (VALID_SURFACES.has(key) && value === true) {
        out[key as MigrationSurface] = true;
      }
    }
    return out;
  },
});

export function dismissMigrationCard(surface: MigrationSurface): void {
  useMigrationCardsStore.getState().set((current) => ({ ...current, [surface]: true }));
}

export function restoreMigrationCard(surface: MigrationSurface): void {
  useMigrationCardsStore.getState().set((current) => {
    const next = { ...current };
    delete next[surface];
    return next;
  });
}

export function restoreAllMigrationCards(): void {
  useMigrationCardsStore.getState().set(() => ({}));
}

export function dismissedMigrationCardCount(dismissed: DismissedMigrationCards): number {
  return MIGRATION_SURFACE_ORDER.filter((surface) => dismissed[surface] === true).length;
}

interface MigrationModalState {
  openSurface: MigrationSurface | null;
  initialSourceId: string | null;
  open(surface: MigrationSurface, sourceId?: string | null): void;
  close(): void;
}

export const useMigrationModalStore = create<MigrationModalState>((set) => ({
  openSurface: null,
  initialSourceId: null,
  open: (surface, sourceId = null) => set({ openSurface: surface, initialSourceId: sourceId }),
  close: () => set({ openSurface: null, initialSourceId: null }),
}));

export function openMigrationModal(surface: MigrationSurface, sourceId?: string | null): void {
  useMigrationModalStore.getState().open(surface, sourceId ?? null);
}

export function closeMigrationModal(): void {
  useMigrationModalStore.getState().close();
}

export interface MigrationBatchRecord {
  id: string;
  surface: MigrationSurface;
  source: string;
  label: string;
  itemCount: number;
  at: number;
  spaceId?: string;
  meta?: Record<string, unknown>;
  undone?: boolean;
}

export const useMigrationHistoryStore = createDeviceSetting<MigrationBatchRecord[]>({
  scope: "shell.migration-history.v1",
  defaults: [],
  normalize: (raw) => {
    if (!Array.isArray(raw)) return [];
    return raw
      .filter((entry): entry is MigrationBatchRecord => {
        if (!entry || typeof entry !== "object") return false;
        const candidate = entry as Partial<MigrationBatchRecord>;
        return (
          typeof candidate.id === "string" &&
          typeof candidate.surface === "string" &&
          VALID_SURFACES.has(candidate.surface) &&
          typeof candidate.source === "string" &&
          typeof candidate.label === "string" &&
          typeof candidate.itemCount === "number" &&
          typeof candidate.at === "number"
        );
      })
      .slice(0, 100);
  },
});

export function recordMigrationBatch(batch: Omit<MigrationBatchRecord, "at" | "undone"> & { at?: number }): void {
  const entry: MigrationBatchRecord = {
    ...batch,
    at: batch.at ?? Date.now(),
    undone: false,
  };
  useMigrationHistoryStore.getState().set((current) => [
    entry,
    ...current.filter((item) => item.id !== entry.id),
  ].slice(0, 100));
}

export function markMigrationBatchUndone(batchId: string): void {
  useMigrationHistoryStore.getState().set((current) =>
    current.map((item) => (item.id === batchId ? { ...item, undone: true } : item)),
  );
}

export type MigrationUndoHandler = (batch: MigrationBatchRecord) => Promise<void>;

const undoHandlers = new Map<MigrationSurface, MigrationUndoHandler>();

export function registerMigrationUndoHandler(
  surface: MigrationSurface,
  handler: MigrationUndoHandler,
): () => void {
  undoHandlers.set(surface, handler);
  return () => {
    if (undoHandlers.get(surface) === handler) {
      undoHandlers.delete(surface);
    }
  };
}

export async function runMigrationBatchUndo(batch: MigrationBatchRecord): Promise<boolean> {
  const handler = undoHandlers.get(batch.surface);
  if (!handler) return false;
  await handler(batch);
  markMigrationBatchUndone(batch.id);
  return true;
}
