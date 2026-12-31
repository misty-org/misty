import type { Workflow } from "@misty/workflows";
import { emptyWorkflow } from "@/desktop/shell/DesktopLayout/workflows/workflow_graph";

export type ExternalWorkflowFormat =
  | "n8n"
  | "make"
  | "zapier"
  | "github-actions"
  | "misty";

export type WebhookReplacementMode = "schedule" | "polling-trigger" | "manual";

export interface DiscoveredLocalSchedule {
  id: string;
  source: "crontab" | "launchd" | "systemd" | "github-actions" | string;
  name: string;
  cron: string;
  summary: string;
  originPath?: string;
}

export interface ParsedWorkflowStep {
  id: string;
  name: string;
  kind: string;
  summary: string;
  isInboundWebhook: boolean;
  isSchedule: boolean;
  cron?: string;
  serviceHint?: string;
}

export interface SetupChecklistItem {
  kind: "secret" | "account" | "bot" | "folder" | "people" | "trigger";
  label: string;
  detail: string;
}

export interface ParsedExternalWorkflow {
  format: ExternalWorkflowFormat;
  name: string;
  steps: ParsedWorkflowStep[];
  edges: { from: string; to: string }[];
  scrubbedSecretSlots: string[];
  hasInboundWebhook: boolean;
  webhookNotes: string[];
  scheduleCron?: string;
  setupChecklist: SetupChecklistItem[];
  /** Scrubbed JSON summary safe to send to Stage 2 AI builder (zero secrets). */
  sanitizedSummary: string;
  /** Original Misty draft (stripped of secrets/accounts) when format === "misty". */
  mistyDraft?: Partial<Workflow>;
}

const SECRET_VALUE_PATTERNS: RegExp[] = [
  /sk-[A-Za-z0-9_-]{16,}/g,
  /gh[pousr]_[A-Za-z0-9]{20,}/g,
  /xox[baprs]-[A-Za-z0-9-]{16,}/g,
  /lin_api_[A-Za-z0-9]{16,}/g,
  /AKIA[0-9A-Z]{16}/g,
  /Bearer\s+[A-Za-z0-9._~+/=-]{16,}/gi,
  /-----BEGIN [A-Z ]*PRIVATE KEY-----[\s\S]*?-----END [A-Z ]*PRIVATE KEY-----/g,
];

const SENSITIVE_KEY_PATTERN =
  /(api[_-]?key|secret|token|password|passwd|auth(orization)?|credential|cookie|private[_-]?key|webhook[_-]?secret|client[_-]?secret)/i;

const WEBHOOK_KIND_PATTERN = /(webhook|catch[_-]?hook|customwebhook|inbound[_-]?http|repository_dispatch)/i;

/** Scrubs secrets from arbitrary strings and records placeholder slot names. */
export function scrubSecretString(input: string, slots: Set<string>): string {
  let out = input;
  for (const pattern of SECRET_VALUE_PATTERNS) {
    out = out.replace(pattern, () => {
      slots.add("IMPORTED_API_KEY");
      return "{{IMPORTED_API_KEY}}";
    });
  }
  return out;
}

/** Recursively strips credentials, auth headers, and secret keys from an object graph. */
export function scrubWorkflowObject(value: unknown, slots: Set<string>, depth = 0): unknown {
  if (depth > 20 || value == null) return value;
  if (typeof value === "string") return scrubSecretString(value, slots);
  if (Array.isArray(value)) {
    return value.map((item) => scrubWorkflowObject(item, slots, depth + 1));
  }
  if (typeof value === "object") {
    const out: Record<string, unknown> = {};
    for (const [key, val] of Object.entries(value as Record<string, unknown>)) {
      if (key === "credentials" || key === "account" || key === "accounts") {
        if (val && typeof val === "object") {
          for (const credKey of Object.keys(val as Record<string, unknown>)) {
            slots.add(credKey.toUpperCase().replace(/[^A-Z0-9]+/g, "_"));
          }
        }
        continue;
      }
      if (SENSITIVE_KEY_PATTERN.test(key)) {
        const slot = key.toUpperCase().replace(/[^A-Z0-9]+/g, "_");
        slots.add(slot);
        out[key] = `{{${slot}}}`;
        continue;
      }
      out[key] = scrubWorkflowObject(val, slots, depth + 1);
    }
    return out;
  }
  return value;
}

export function detectExternalWorkflowFormat(text: string): ExternalWorkflowFormat {
  const trimmed = text.trim();
  if (trimmed.startsWith("{") || trimmed.startsWith("[")) {
    try {
      const parsed = JSON.parse(trimmed) as Record<string, unknown>;
      if (parsed.blocks && typeof parsed.blocks === "object" && Array.isArray(parsed.edges)) {
        return "misty";
      }
      if (Array.isArray(parsed.nodes) && parsed.connections && typeof parsed.connections === "object") {
        return "n8n";
      }
      if (Array.isArray(parsed.flow)) {
        return "make";
      }
      if (Array.isArray(parsed.zaps) || Array.isArray(parsed.steps)) {
        return "zapier";
      }
    } catch {
      // Fall through to YAML detection.
    }
  }
  if (/^\s*on\s*:/m.test(trimmed) && /^\s*jobs\s*:/m.test(trimmed)) {
    return "github-actions";
  }
  throw new Error("Unsupported workflow format. Upload n8n JSON, Make blueprint JSON, Zapier JSON, GitHub Actions YAML, or Misty JSON.");
}

function buildChecklist(
  steps: readonly ParsedWorkflowStep[],
  slots: readonly string[],
  hasInboundWebhook: boolean,
): SetupChecklistItem[] {
  const list: SetupChecklistItem[] = [];
  for (const slot of slots) {
    list.push({
      kind: "secret",
      label: `Add secret ${slot}`,
      detail: "Stripped during import. Bind your own key in Accounts & secrets before deploying.",
    });
  }
  const services = [...new Set(steps.map((s) => s.serviceHint).filter((s): s is string => Boolean(s)))];
  for (const svc of services) {
    list.push({
      kind: "account",
      label: `Connect ${svc} account`,
      detail: "Select your local API key or token in Accounts & secrets.",
    });
  }
  if (hasInboundWebhook) {
    list.push({
      kind: "trigger",
      label: "Confirm local polling trigger or schedule",
      detail: "Misty never exposes inbound webhooks; replace the webhook with a schedule or polling trigger.",
    });
    list.push({
      kind: "people",
      label: "Pick allowed people for event triggers",
      detail: "Set which senders may trigger this workflow if using a service trigger.",
    });
  }
  list.push({
    kind: "bot",
    label: "Review target Bot or local folder",
    detail: "Saved as a local draft (not live). Assign a Bot or Build folder and deploy when ready.",
  });
  return list;
}

function parseN8n(raw: Record<string, unknown>, slots: Set<string>): ParsedExternalWorkflow {
  const clean = scrubWorkflowObject(raw, slots) as Record<string, unknown>;
  const name = String(clean.name ?? "Imported n8n workflow").trim() || "Imported n8n workflow";
  const nodes = Array.isArray(clean.nodes) ? (clean.nodes as Record<string, unknown>[]) : [];
  const steps: ParsedWorkflowStep[] = nodes.map((node, idx) => {
    const type = String(node.type ?? "action");
    const stepName = String(node.name ?? `Step ${idx + 1}`);
    const isWebhook = WEBHOOK_KIND_PATTERN.test(type);
    const isSchedule = /cron|scheduleTrigger/i.test(type);
    const params = (node.parameters ?? {}) as Record<string, unknown>;
    const cron =
      typeof params.cronExpression === "string"
        ? params.cronExpression
        : isSchedule
          ? "0 9 * * *"
          : undefined;
    const serviceHint = type.replace(/^n8n-nodes-base\./i, "").split(".")[0];
    return {
      id: String(node.id ?? `n${idx + 1}`),
      name: stepName,
      kind: type,
      summary: `${stepName} (${type})`,
      isInboundWebhook: isWebhook,
      isSchedule,
      cron,
      serviceHint: isWebhook || isSchedule ? undefined : serviceHint,
    };
  });

  const byName = new Map(steps.map((s) => [s.name, s.id]));
  const edges: { from: string; to: string }[] = [];
  const connections = (clean.connections ?? {}) as Record<string, Record<string, unknown>>;
  for (const [srcName, outputs] of Object.entries(connections)) {
    const fromId = byName.get(srcName);
    if (!fromId || !outputs || typeof outputs !== "object") continue;
    const main = Array.isArray(outputs.main) ? (outputs.main as unknown[][]) : [];
    for (const branch of main) {
      if (!Array.isArray(branch)) continue;
      for (const link of branch) {
        const targetName = (link as { node?: string })?.node;
        const toId = targetName ? byName.get(targetName) : undefined;
        if (toId) edges.push({ from: fromId, to: toId });
      }
    }
  }

  const webhookSteps = steps.filter((s) => s.isInboundWebhook);
  const scheduleCron = steps.find((s) => s.cron)?.cron;
  const scrubbedSecretSlots = [...slots];
  return {
    format: "n8n",
    name,
    steps,
    edges,
    scrubbedSecretSlots,
    hasInboundWebhook: webhookSteps.length > 0,
    webhookNotes: webhookSteps.map(
      (s) => `Inbound webhook "${s.name}" cannot listen publicly in Misty; convert to a local polling trigger or schedule.`,
    ),
    scheduleCron,
    setupChecklist: buildChecklist(steps, scrubbedSecretSlots, webhookSteps.length > 0),
    sanitizedSummary: JSON.stringify({ format: "n8n", name, steps, edges }),
  };
}

function parseMake(raw: Record<string, unknown>, slots: Set<string>): ParsedExternalWorkflow {
  const clean = scrubWorkflowObject(raw, slots) as Record<string, unknown>;
  const name = String(clean.name ?? "Imported Make blueprint").trim() || "Imported Make blueprint";
  const flow = Array.isArray(clean.flow) ? (clean.flow as Record<string, unknown>[]) : [];
  const steps: ParsedWorkflowStep[] = flow.map((mod, idx) => {
    const moduleType = String(mod.module ?? "action");
    const isWebhook = WEBHOOK_KIND_PATTERN.test(moduleType);
    const stepName = String(
      (mod.metadata as { designer?: { name?: string } } | undefined)?.designer?.name ??
        moduleType,
    );
    return {
      id: String(mod.id ?? `m${idx + 1}`),
      name: stepName,
      kind: moduleType,
      summary: `${stepName} (${moduleType})`,
      isInboundWebhook: isWebhook,
      isSchedule: false,
      serviceHint: isWebhook ? undefined : moduleType.split(":")[0],
    };
  });
  const edges = steps.slice(0, -1).map((s, idx) => ({ from: s.id, to: steps[idx + 1]!.id }));
  const webhookSteps = steps.filter((s) => s.isInboundWebhook);
  const scrubbedSecretSlots = [...slots];
  return {
    format: "make",
    name,
    steps,
    edges,
    scrubbedSecretSlots,
    hasInboundWebhook: webhookSteps.length > 0,
    webhookNotes: webhookSteps.map(
      (s) => `Make webhook "${s.name}" replaced with a local polling trigger or schedule.`,
    ),
    setupChecklist: buildChecklist(steps, scrubbedSecretSlots, webhookSteps.length > 0),
    sanitizedSummary: JSON.stringify({ format: "make", name, steps, edges }),
  };
}

function parseZapier(raw: Record<string, unknown>, slots: Set<string>): ParsedExternalWorkflow {
  const clean = scrubWorkflowObject(raw, slots) as Record<string, unknown>;
  const firstZap = Array.isArray(clean.zaps)
    ? ((clean.zaps[0] as Record<string, unknown> | undefined) ?? clean)
    : clean;
  const name = String(firstZap.title ?? firstZap.name ?? "Imported Zap").trim() || "Imported Zap";
  const rawSteps = Array.isArray(firstZap.steps)
    ? (firstZap.steps as Record<string, unknown>[])
    : Array.isArray(firstZap.nodes)
      ? (firstZap.nodes as Record<string, unknown>[])
      : [];
  const steps: ParsedWorkflowStep[] = rawSteps.map((st, idx) => {
    const app = String(st.app ?? st.selected_api ?? "action");
    const action = String(st.action ?? st.type ?? "step");
    const combined = `${app}:${action}`;
    const isWebhook = WEBHOOK_KIND_PATTERN.test(combined);
    const isSchedule = /schedule/i.test(combined);
    return {
      id: String(st.id ?? `z${idx + 1}`),
      name: String(st.title ?? `${app} ${action}`),
      kind: combined,
      summary: `${app} — ${action}`,
      isInboundWebhook: isWebhook,
      isSchedule,
      cron: isSchedule ? "0 9 * * *" : undefined,
      serviceHint: isWebhook || isSchedule ? undefined : app,
    };
  });
  const edges = steps.slice(0, -1).map((s, idx) => ({ from: s.id, to: steps[idx + 1]!.id }));
  const webhookSteps = steps.filter((s) => s.isInboundWebhook);
  const scrubbedSecretSlots = [...slots];
  return {
    format: "zapier",
    name,
    steps,
    edges,
    scrubbedSecretSlots,
    hasInboundWebhook: webhookSteps.length > 0,
    webhookNotes: webhookSteps.map(
      (s) => `Zapier webhook "${s.name}" converted to a local polling trigger or schedule.`,
    ),
    scheduleCron: steps.find((s) => s.cron)?.cron,
    setupChecklist: buildChecklist(steps, scrubbedSecretSlots, webhookSteps.length > 0),
    sanitizedSummary: JSON.stringify({ format: "zapier", name, steps, edges }),
  };
}

function parseGithubActionsYaml(text: string, slots: Set<string>): ParsedExternalWorkflow {
  const scrubbed = scrubSecretString(text, slots);
  let name = "Imported GitHub Actions workflow";
  let cron: string | undefined;
  let hasWebhook = false;
  const steps: ParsedWorkflowStep[] = [];
  for (const rawLine of scrubbed.split(/\r?\n/)) {
    const line = rawLine.trim();
    if (name === "Imported GitHub Actions workflow" && line.startsWith("name:")) {
      const val = line.slice(5).trim().replace(/^['"]|['"]$/g, "");
      if (val) name = val;
    }
    if (line.startsWith("- cron:") || line.startsWith("cron:")) {
      const expr = line
        .replace(/^-?\s*cron:/, "")
        .split("#")[0]!
        .trim()
        .replace(/^['"]|['"]$/g, "");
      if (expr.split(/\s+/).length === 5) cron = expr;
    }
    if (/repository_dispatch/i.test(line)) hasWebhook = true;
    const secretMatches = line.matchAll(/\$\{\{\s*secrets\.([A-Za-z0-9_]+)\s*\}\}/g);
    for (const m of secretMatches) {
      if (m[1]) slots.add(m[1]);
    }
    if (line.startsWith("- name:") || line.startsWith("- uses:") || line.startsWith("- run:")) {
      const label = line.replace(/^-\s*(name|uses|run):\s*/, "").trim().slice(0, 80);
      if (label) {
        steps.push({
          id: `gha_${steps.length + 1}`,
          name: label,
          kind: line.startsWith("- uses:") ? "action" : "run",
          summary: label,
          isInboundWebhook: false,
          isSchedule: false,
        });
      }
    }
  }
  const edges = steps.slice(0, -1).map((s, idx) => ({ from: s.id, to: steps[idx + 1]!.id }));
  const scrubbedSecretSlots = [...slots];
  return {
    format: "github-actions",
    name,
    steps,
    edges,
    scrubbedSecretSlots,
    hasInboundWebhook: hasWebhook,
    webhookNotes: hasWebhook
      ? ["repository_dispatch webhook cannot listen publicly in Misty; use GitHub polling trigger or schedule."]
      : [],
    scheduleCron: cron,
    setupChecklist: buildChecklist(steps, scrubbedSecretSlots, hasWebhook),
    sanitizedSummary: JSON.stringify({ format: "github-actions", name, cron, steps }),
  };
}

/** Stage 1 deterministic parser + secret scrubber + inbound webhook detector. */
export function parseExternalWorkflowText(text: string): ParsedExternalWorkflow {
  const format = detectExternalWorkflowFormat(text);
  const slots = new Set<string>();
  if (format === "github-actions") {
    return parseGithubActionsYaml(text, slots);
  }
  const parsed = JSON.parse(text) as Record<string, unknown>;
  if (format === "n8n") return parseN8n(parsed, slots);
  if (format === "make") return parseMake(parsed, slots);
  if (format === "zapier") return parseZapier(parsed, slots);

  // Misty JSON (sanitized of any stray secret values or local account/bot IDs)
  const clean = scrubWorkflowObject(parsed, slots) as Partial<Workflow>;
  const name = String(clean.name ?? "Imported workflow").trim() || "Imported workflow";
  const blocks = Object.values(clean.blocks ?? {});
  const steps: ParsedWorkflowStep[] = blocks.map((b) => ({
    id: b.id,
    name: b.name,
    kind: b.type,
    summary: `${b.name} (${b.type})`,
    isInboundWebhook: false,
    isSchedule: b.type === "schedule",
  }));
  const scrubbedSecretSlots = [...slots];
  return {
    format: "misty",
    name,
    steps,
    edges: (clean.edges ?? []).map((e) => ({ from: e.source, to: e.target })),
    scrubbedSecretSlots,
    hasInboundWebhook: false,
    webhookNotes: [],
    setupChecklist: buildChecklist(steps, scrubbedSecretSlots, false),
    sanitizedSummary: JSON.stringify({ format: "misty", name, steps }),
    mistyDraft: { ...clean, name },
  };
}

/** Builds a clean native Misty local draft workflow (never deployed) from a Stage 1 parse. */
export function buildDraftFromExternalWorkflow(
  parsed: ParsedExternalWorkflow,
  options: {
    webhookReplacement?: WebhookReplacementMode;
    targetBotId?: string;
    timezone?: string;
  } = {},
): Partial<Workflow> {
  if (parsed.format === "misty" && parsed.mistyDraft) {
    return parsed.mistyDraft;
  }
  const tz = options.timezone ?? Intl.DateTimeFormat().resolvedOptions().timeZone ?? "UTC";
  const base = emptyWorkflow(parsed.name);
  const startId = "start_1";
  const useSchedule =
    Boolean(parsed.scheduleCron) ||
    (parsed.hasInboundWebhook && (options.webhookReplacement ?? "schedule") === "schedule");
  const startBlock = useSchedule
    ? {
        id: startId,
        type: "schedule",
        name: "Schedule",
        position: { x: 80, y: 120 },
        values: { cron: parsed.scheduleCron ?? "*/15 * * * *", timezone: tz },
        enabled: true,
      }
    : {
        id: startId,
        type: "start",
        name: "Start",
        position: { x: 80, y: 120 },
        values: {},
        enabled: true,
      };

  const stepSummary = parsed.steps
    .map((s, idx) => `${idx + 1}. ${s.name} (${s.kind})`)
    .join("\n");
  const actionId = "step_1";
  const actionBlock = options.targetBotId
    ? {
        id: actionId,
        type: "bot",
        name: "Run Bot",
        position: { x: 380, y: 120 },
        values: {
          bot: options.targetBotId,
          prompt: `Run imported ${parsed.format} workflow "${parsed.name}":\n${stepSummary}`,
        },
        enabled: true,
      }
    : {
        id: actionId,
        type: "function",
        name: "Imported steps",
        position: { x: 380, y: 120 },
        values: {
          code: `// Draft imported from ${parsed.format}: ${parsed.name}\n// Steps:\n${parsed.steps.map((s) => `// - ${s.name} (${s.kind})`).join("\n")}\nreturn { status: "draft" };`,
        },
        enabled: true,
      };

  return {
    ...base,
    name: parsed.name,
    blocks: {
      [startId]: startBlock,
      [actionId]: actionBlock,
    },
    edges: [
      {
        id: "e_start_1",
        source: startId,
        sourceHandle: "source",
        target: actionId,
      },
    ],
  };
}

/** Builds a native `Schedule -> Bot` or `Schedule -> Workflow` draft from a discovered local schedule. */
export function buildDraftFromLocalSchedule(
  schedule: DiscoveredLocalSchedule,
  mode: "bot" | "workflow",
  botId?: string,
  timezone?: string,
): Partial<Workflow> {
  const tz = timezone ?? Intl.DateTimeFormat().resolvedOptions().timeZone ?? "UTC";
  const base = emptyWorkflow(schedule.name);
  const startId = "schedule_1";
  const targetId = "action_1";
  const actionBlock =
    mode === "bot"
      ? {
          id: targetId,
          type: "bot",
          name: "Scheduled Bot",
          position: { x: 380, y: 120 },
          values: {
            bot: botId ?? "",
            prompt: `Run scheduled job "${schedule.name}" (${schedule.source}): ${schedule.summary}`,
          },
          enabled: true,
        }
      : {
          id: targetId,
          type: "function",
          name: "Scheduled task",
          position: { x: 380, y: 120 },
          values: {
            code: `// Imported from ${schedule.source}: ${schedule.name}\n// Original summary: ${schedule.summary}\nreturn { ok: true };`,
          },
          enabled: true,
        };
  return {
    ...base,
    name: schedule.name,
    blocks: {
      [startId]: {
        id: startId,
        type: "schedule",
        name: "Schedule",
        position: { x: 80, y: 120 },
        values: { cron: schedule.cron, timezone: tz },
        enabled: true,
      },
      [targetId]: actionBlock,
    },
    edges: [
      {
        id: "e_sched_1",
        source: startId,
        sourceHandle: "source",
        target: targetId,
      },
    ],
  };
}

/** Builds the scrubbed Stage 2 AI builder prompt (contains zero secrets). */
export function buildAiTranslationPrompt(
  parsed: ParsedExternalWorkflow,
  webhookReplacement: WebhookReplacementMode,
): string {
  const webhookInstruction = parsed.hasInboundWebhook
    ? `Replace any inbound webhook with a ${webhookReplacement === "polling-trigger" ? "local polling trigger block" : "schedule block"} because Misty never exposes inbound webhooks.`
    : "";
  return [
    `Translate this sanitized ${parsed.format} workflow into native Misty workflow blocks, edges, and tables if needed.`,
    webhookInstruction,
    "Never invent or include API keys, passwords, or accounts; reference secrets only via {{SECRET_NAME}} placeholders.",
    `Sanitized source specification:\n${parsed.sanitizedSummary}`,
  ]
    .filter(Boolean)
    .join("\n\n");
}
