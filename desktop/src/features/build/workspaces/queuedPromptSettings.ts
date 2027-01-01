import { migrateSavedMode } from "@misty/agent-kit/engines/engineModes";
import { effortLabel } from "@misty/agent-kit/engines/engineModels";
import { modelName } from "@misty/agent-kit/engines/modelNames";
import { rememberedEffort, useComposerChoices } from "@features/agents/composerControls";
import { engineDisplayName } from "@features/agents/engineCatalog";
import { chooseMode, effectivePermissionMode } from "@features/agents/composerControls";
import { useCollaborationStore } from "@features/agents/composerControls";

/** Settings snapshot captured when a turn starts or when a follow-up is queued. */
export interface QueuedTurnSettings {
  engine?: string;
  model?: string;
  effort?: string;
  mode?: string;
}

export interface SettingChange {
  field: "engine" | "model" | "effort" | "mode";
  label: string;
  from: string;
  to: string;
  rawFrom: string;
  rawTo: string;
}

const MODE_LABELS: Record<string, string> = {
  supervised: "Supervised",
  "accept-edits": "Accept edits",
  auto_judge: "Auto (judge)",
  plan: "Plan",
  "full-access": "Full access",
};

export function normalizeTurnMode(
  rawMode: string | undefined,
  planning: boolean,
  engine?: string,
): string {
  if (planning) return "plan";
  const migrated = migrateSavedMode([], rawMode);
  if (migrated) return migrated;
  const trimmed = rawMode?.trim() ?? "";
  if (trimmed) return trimmed;
  return engine === "gemini" ? "supervised" : "accept-edits";
}

export function readCurrentTurnSettings(
  conversationId: string,
  engine?: string,
): QueuedTurnSettings {
  const normalizedEngine = (engine ?? "").trim();
  const composerState = useComposerChoices.getState();
  const choices = conversationId
    ? (composerState.byConversation[conversationId] ?? composerState.draft)
    : composerState.draft;
  const model = (choices.model ?? "").trim();
  const effort =
    (choices.effort ?? "").trim() ||
    (normalizedEngine && model ? (rememberedEffort(normalizedEngine, model) ?? "").trim() : "");

  const collabState = useCollaborationStore.getState();
  const convCollab = conversationId ? collabState.byConversation[conversationId] : undefined;
  const rawMode = effectivePermissionMode(convCollab, collabState.draftPermissionMode);
  const planning = conversationId
    ? collabState.modeFor(conversationId) === "plan"
    : collabState.draftMode === "plan";
  const mode = normalizeTurnMode(rawMode, planning, normalizedEngine);

  return {
    engine: normalizedEngine,
    model,
    effort,
    mode,
  };
}

export function formatEngineLabel(engine: string): string {
  return engine ? engineDisplayName(engine) : "Default";
}

export function formatModelLabel(model: string): string {
  return model ? modelName(model, model) : "Default model";
}

export function formatEffortLabel(effort: string): string {
  return effort ? effortLabel(effort) : "Default";
}

export function formatModeLabel(mode: string): string {
  if (!mode) return "Default";
  const canonical = migrateSavedMode([], mode) ?? mode;
  return MODE_LABELS[canonical] ?? canonical.charAt(0).toUpperCase() + canonical.slice(1);
}

export function diffTurnSettings(
  active: QueuedTurnSettings | null | undefined,
  next: QueuedTurnSettings | null | undefined,
): SettingChange[] {
  if (!active || !next) return [];
  const changes: SettingChange[] = [];

  const activeEngine = (active.engine ?? "").trim();
  const nextEngine = (next.engine ?? "").trim();
  if (activeEngine && nextEngine && activeEngine !== nextEngine) {
    changes.push({
      field: "engine",
      label: "Agent",
      from: formatEngineLabel(activeEngine),
      to: formatEngineLabel(nextEngine),
      rawFrom: activeEngine,
      rawTo: nextEngine,
    });
  }

  const activeModel = (active.model ?? "").trim();
  const nextModel = (next.model ?? "").trim();
  if (activeModel !== nextModel) {
    changes.push({
      field: "model",
      label: "Model",
      from: formatModelLabel(activeModel),
      to: formatModelLabel(nextModel),
      rawFrom: activeModel,
      rawTo: nextModel,
    });
  }

  const activeEffort = (active.effort ?? "").trim();
  const nextEffort = (next.effort ?? "").trim();
  if (activeEffort !== nextEffort) {
    changes.push({
      field: "effort",
      label: "Effort",
      from: formatEffortLabel(activeEffort),
      to: formatEffortLabel(nextEffort),
      rawFrom: activeEffort,
      rawTo: nextEffort,
    });
  }

  const activeMode = (active.mode ?? "").trim();
  const nextMode = (next.mode ?? "").trim();
  if (activeMode && nextMode && activeMode !== nextMode) {
    changes.push({
      field: "mode",
      label: "Mode",
      from: formatModeLabel(activeMode),
      to: formatModeLabel(nextMode),
      rawFrom: activeMode,
      rawTo: nextMode,
    });
  }

  return changes;
}

/**
 * Formats a concise badge and tooltip for a queued prompt that carries updated settings.
 * Returns null when the queued prompt matches the active turn's settings.
 */
export function formatSettingsBadge(
  settings: QueuedTurnSettings | undefined,
  active?: QueuedTurnSettings | null,
): { badge: string; tooltip: string } | null {
  if (!settings) return null;
  if (active) {
    const changes = diffTurnSettings(active, settings);
    if (!changes.length) return null;
    const badge = changes.map((change) => change.to).join(", ");
    const tooltip = changes
      .map((change) => `${change.label}: ${change.from} → ${change.to}`)
      .join(", ");
    return { badge, tooltip };
  }

  // No active turn (e.g. restored after reload or stop): only surface explicit non-default choices.
  const parts: string[] = [];
  const details: string[] = [];
  if (settings.model) {
    const label = formatModelLabel(settings.model);
    parts.push(label);
    details.push(`Model: ${label}`);
  }
  if (settings.effort) {
    const label = formatEffortLabel(settings.effort);
    parts.push(label);
    details.push(`Effort: ${label}`);
  }
  if (settings.mode && settings.mode !== "accept-edits") {
    const label = formatModeLabel(settings.mode);
    parts.push(label);
    details.push(`Mode: ${label}`);
  }
  if (!parts.length) return null;
  return {
    badge: parts.join(", "),
    tooltip: `Next turn uses ${details.join(", ")}`,
  };
}

/** Applies a queued prompt's captured settings before its turn starts. */
export async function applyQueuedTurnSettings(
  account: string,
  conversationId: string,
  settings: QueuedTurnSettings | undefined,
): Promise<void> {
  if (!settings || !conversationId) return;

  const composerState = useComposerChoices.getState();
  const current = composerState.byConversation[conversationId] ?? composerState.draft;
  const patch: Partial<{ model: string; effort: string }> = {};
  if (settings.model !== undefined && settings.model !== (current.model ?? "")) {
    patch.model = settings.model;
  }
  if (settings.effort !== undefined && settings.effort !== (current.effort ?? "")) {
    patch.effort = settings.effort;
  }
  if (Object.keys(patch).length > 0) {
    composerState.choose(account, conversationId, patch);
  }

  if (settings.mode) {
    const collab = useCollaborationStore.getState();
    const convCollab = collab.byConversation[conversationId];
    const currentMode = normalizeTurnMode(
      effectivePermissionMode(convCollab, collab.draftPermissionMode),
      collab.modeFor(conversationId) === "plan",
      settings.engine,
    );
    if (currentMode !== settings.mode) {
      await chooseMode(conversationId, settings.mode).catch(() => undefined);
    }
  }
}

export function sanitizePersistedSettings(raw: unknown): QueuedTurnSettings | undefined {
  if (!raw || typeof raw !== "object") return undefined;
  const record = raw as Record<string, unknown>;
  const out: QueuedTurnSettings = {};
  if (typeof record.engine === "string" && record.engine.trim()) {
    out.engine = record.engine.trim().slice(0, 120);
  }
  if (typeof record.model === "string") {
    out.model = record.model.trim().slice(0, 200);
  }
  if (typeof record.effort === "string") {
    out.effort = record.effort.trim().slice(0, 64);
  }
  if (typeof record.mode === "string" && record.mode.trim()) {
    out.mode = record.mode.trim().slice(0, 64);
  }
  return Object.keys(out).length ? out : undefined;
}
