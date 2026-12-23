import type { OwnerBotMention, ServerBot } from "@misty/work/bots/bots_api";
import { delegationAfter } from "@misty/work/bots/delegations";
import { fromDurableDelegation } from "@misty/work/bots/bot_records";
import type { HostDurableBotDelegation, HostDurableBotSchedule, HostProviderStatus, HostStreamEvent, HostStreamHandle } from "@misty/work/host/host_types";
import type { HostStreamHandlers } from "@misty/work/host/host_connection";
import { Refused } from "@misty/work/host/refused";
import { workspaceIds } from "./sample_ids";
import { newId } from "./turn_events";

// Invented Bots, and computers that run them. Delete this file when the real client lands.

const minute = 60_000;
const ago = (minutes: number) => Date.now() - minutes * minute;
const iso = (minutes: number) => new Date(ago(minutes)).toISOString();

const bot = (id: string, name: string, avatar: string, computer: string, provider: string, instructions: string, model = ""): ServerBot => ({
  id,
  name,
  avatar,
  home_device_id: computer,
  thread_id: `thread-${id}`,
  provider,
  model,
  instructions,
  revision: 1,
  archived_at: null,
  created_at: iso(60 * 24 * 20),
  updated_at: iso(60),
});

export const serverBots: ServerBot[] = [
  bot("triage", "Triage", "amber-cloud", "mini", "claude", "Sort new issues by area and by how much they hurt customers. Link duplicates. Never close an issue.", "sonnet"),
  bot("release", "Release notes", "violet-squircle", "tower", "codex", "Write what shipped this week in plain words, for customers and not for engineers."),
  bot("research", "Researcher", "teal-squircle", "mbp", "grok", ""),
];

const mention = (id: string, message: string, chat: string, status: OwnerBotMention["status"], draft: string, minutes: number): OwnerBotMention => ({
  id,
  server_id: "server",
  owner_user_id: "me",
  bot_id: "triage",
  space_id: "harbor",
  conversation_id: chat,
  source_message_id: message,
  status,
  draft_body: draft,
  revision: 1,
  created_at: iso(minutes),
  updated_at: iso(minutes),
});

export const mentions: OwnerBotMention[] = [
  mention("m1", "o1", "orders", "draft_ready", "Yes, the same webhook timeout as on Monday. 4 deliveries failed between 8:12 and 8:19. All 4 have been sent again.", 40),
  mention("m2", "s6", "storefront", "pending", "", 27),
  mention("m3", "s2", "storefront", "published", "Yes. It matches **EU promo codes skip tax**, opened last week.", 60 * 26),
];

type DeviceWork = HostDurableBotDelegation;
const deviceWork = (id: string, workspace: [id: string, name: string, computer: string, computerName: string], prompt: string, status: DeviceWork["status"], minutes: number, more: Partial<DeviceWork> = {}): DeviceWork => ({
  delegation_id: id,
  bot_id: "triage",
  parent_request_id: `parent-${id}`,
  child_request_id: `child-${id}`,
  run_id: `run-${id}`,
  target_workspace_id: workspace[0],
  target_workspace_name: workspace[1],
  target_device_id: workspace[2],
  target_device_name: workspace[3],
  target_session_id: `sess-${id}`,
  provider: "claude",
  prompt,
  status,
  output: "",
  pending_approvals: [],
  created_at_ms: ago(minutes),
  updated_at_ms: ago(minutes),
  ...more,
});

const storefront: Parameters<typeof deviceWork>[1] = [workspaceIds.storefront, "storefront", "mbp", "MacBook Pro"];
const delegations: DeviceWork[] = [
  deviceWork("d1", storefront, "Check whether issue 412 still happens on main, and add a failing test if it does.", "needs_input", 6, {
    output: "It still happens. I wrote a test that fails, and I'd like to push it on its own branch.",
    pending_approvals: [{ request_id: "d1-push", tool: "command", summary: "git push -u origin test/issue-412", status: "pending" }],
  }),
  deviceWork("d2", [workspaceIds.infra, "infra", "tower", "Linux tower"], "Find out why last night's backup took 3 hours.", "offline_blocked", 90, { error: '"Linux tower" is offline or remote control is off. Nothing was sent to another computer.' }),
  deviceWork("d3", storefront, "List every place that reads the promo code from the URL.", "completed", 60 * 20, {
    output: "Three places read it:\n\n- `src/checkout/promo.ts`\n- `src/cart/CartBanner.tsx`\n- `src/lib/url_state.ts`\n\nOnly the first one checks that it hasn't expired.",
  }),
];

const schedule = (id: string, name: string, prompt: string, cron: string, more: Partial<HostDurableBotSchedule> = {}): HostDurableBotSchedule => ({
  id,
  bot_id: "triage",
  name,
  prompt,
  cron,
  timezone: "Europe/Berlin",
  retry_limit: 1,
  missed_run_policy: "run_once",
  enabled: true,
  created_at_ms: ago(60 * 24 * 14),
  updated_at_ms: ago(60 * 24),
  ...more,
});

const schedules: HostDurableBotSchedule[] = [
  schedule("s1", "Morning sort", "Sort every issue opened since yesterday.", "0 8 * * 1-5", { last_run_at_ms: ago(200), last_outcome: "completed" }),
  schedule("s2", "Weekly summary", "Sum up the week's issues in five lines.", "30 16 * * 5", { last_run_at_ms: ago(60 * 24 * 4), last_outcome: "failed", last_error: "Claude Code reached its usage limit." }),
];
const folders: Record<string, string> = { "thread-triage": "/Users/sample/code/orders-api" };

const provider = (id: string, authState: HostProviderStatus["authState"], more: Partial<HostProviderStatus> = {}): HostProviderStatus => ({ id, installed: true, authState, checkedAtMs: ago(1), ...more });
const providers = [
  provider("claude", "signed_in"),
  provider("codex", "signed_in"),
  provider("grok", "signed_out"),
  provider("gemini", "expired"),
  provider("opencode", "unknown", { installed: false }),
  provider("cursor", "unknown"),
];

const viewers = new Set<HostStreamHandlers<HostStreamEvent>>();
const tell = (event: HostStreamEvent) => viewers.forEach((viewer) => viewer.onData(event));
const find = (id: unknown) => {
  const found = delegations.find((item) => item.delegation_id === id);
  if (!found) throw new Refused("That work is gone.", "denied");
  return found;
};

/** Says what an agent did, one step after another. */
function play(session: string, run: string, texts: string[]) {
  const item = newId();
  let said = "";
  const step = (left: string[]) => {
    const [next, ...rest] = left;
    if (next === undefined) return tell({ event: "engine.output", session, output: { type: "terminal", data: { turnId: run, outcome: "completed" } } });
    said += next;
    tell({ event: "engine.output", session, output: { type: "item_upserted", data: { type: "assistant_message", id: item, turnId: run, text: said } } });
    setTimeout(() => step(rest), 900);
  };
  setTimeout(() => step(texts), 900);
}

type Args = Record<string, unknown>;
export const botSamples: Record<string, (args: Args) => unknown> = {
  "providers.probe": () => ({ providers }),
  "bot.state.get": ({ bot_id }) => ({
    delegations: delegations.filter((item) => item.bot_id === bot_id),
    schedules: schedules.filter((item) => item.bot_id === bot_id),
    folders,
    reconciled_after_restart: false,
  }),
  "bot.folder.set": ({ session, folder }) => {
    folders[String(session)] = String(folder ?? "");
    return { folder };
  },
  "bot.schedule.upsert": ({ setup: _, ...args }) => {
    const known = schedules.find((item) => item.id === args.id);
    const saved = { ...(known ?? schedule(newId(), "", "", "")), ...args, id: String(args.id ?? newId()) } as HostDurableBotSchedule;
    if (known) Object.assign(known, saved);
    else schedules.unshift(saved);
    return { schedule: saved };
  },
  "bot.schedule.set_enabled": ({ schedule_id, enabled }) => ({ schedule: Object.assign(schedules.find((item) => item.id === schedule_id) ?? {}, { enabled }) }),
  "bot.schedule.delete": ({ schedule_id }) => {
    schedules.splice(schedules.findIndex((item) => item.id === schedule_id), 1);
    return { deleted: true };
  },
  "bot.schedule.run": ({ schedule_id }) => {
    const item = schedules.find((each) => each.id === schedule_id);
    if (!item) throw new Refused("That schedule is gone.", "denied");
    return {
      run: { occurrence_id: newId(), schedule_id, bot_id: item.bot_id, run_id: newId(), due_iso: iso(0), prompt: item.prompt, outcome: "running", reply: "", started_at_ms: Date.now() },
    };
  },
  "bot.delegation.dispatch": (args) => {
    const { target_online, target_revoked: _, ...fields } = args;
    const made = { ...deviceWork("", ["", "", "", ""], "", target_online ? "accepted" : "offline_blocked", 0), ...fields } as DeviceWork;
    delegations.unshift(made);
    return { delegation: made, idempotent_replay: false };
  },
  "bot.delegation.event": ({ delegation_id, kind, payload }) => {
    const found = find(delegation_id);
    const { status, output, error } = delegationAfter(fromDurableDelegation(found, "mini"), { kind, payload } as Parameters<typeof delegationAfter>[1]);
    return { delegation: Object.assign(found, { status, output, error }) };
  },
  "bot.delegation.answer": ({ delegation_id, decision }) => {
    const found = find(delegation_id);
    found.pending_approvals = found.pending_approvals.map((item) => ({ ...item, status: "decided" }));
    found.status = decision === "allow_once" ? "running" : "canceled";
    return { ok: true, delegation: found };
  },
  "bot.delegation.cancel": ({ delegation_id }) => ({ ok: true, delegation: Object.assign(find(delegation_id), { status: "canceled" }) }),
  "remote.turn.start": ({ session, run_id }) => {
    play(String(session), String(run_id), ["I'm looking at how this works today.", "\n\nDone. ", "The cause is one setting, and I left a note on where to change it."]);
    return { accepted: true, session, run_id };
  },
  "remote.turn.answer": ({ session }) => {
    const found = delegations.find((item) => item.target_session_id === session);
    if (found?.status === "running") play(String(session), found.run_id, [`${found.output}\n\nPushed. The branch is \`test/issue-412\`.`]);
    return { ok: true };
  },
  "turn.stop": () => ({ ok: true }),
};

export function sampleEvents(handlers: HostStreamHandlers<HostStreamEvent>): HostStreamHandle<unknown> {
  viewers.add(handlers);
  return { initial: {}, streamId: newId(), close: () => void viewers.delete(handlers) };
}
