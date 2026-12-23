import type { EngineId } from "@misty/work/engines/engine_names";
import type { ConversationTurn, TurnStatus } from "@misty/work/conversation/saved_turns";
import type { QueuedAttachment, QueuedMessage } from "@misty/work/host/queued_messages";
import type { Item, ItemBody } from "@misty/work/turns/turn_item_types";
import { itemEvent, newId, newTurn, withEvents } from "./turn_events";
import { workspaceIds } from "./sample_ids";
import type { Computer, Conversation, Workspace } from "./types";

// Invented content for designing the screens. Delete this file when the real client lands.

export const computers: Computer[] = [
  { id: "mbp", name: "MacBook Pro", online: true, main: true },
  { id: "mini", name: "Mac mini", online: true },
  { id: "tower", name: "Linux tower", online: false, lastSeen: "yesterday" },
];

/** Every device reads this list from the server. */
export const workspaces: Workspace[] = [
  { id: workspaceIds.storefront, name: "storefront", computerId: "mbp" },
  { id: workspaceIds.currency, name: "feat/currency", computerId: "mbp" },
  { id: workspaceIds.api, name: "orders-api", computerId: "mini" },
  { id: workspaceIds.notes, name: "field-notes", computerId: "mbp" },
  { id: workspaceIds.brand, name: "Brand assets", computerId: "mbp" },
  { id: workspaceIds.infra, name: "infra", computerId: "tower" },
];

const minute = 60_000;
const ago = (minutes: number) => new Date(Date.now() - minutes * minute).toISOString();

type Event = Parameters<typeof withEvents>[1][number];
const said = (text: string): Event => ["text_delta", { delta: text }];
const thought = (text: string): Event => ["reasoning_delta", { delta: text }];
/** A step that took `seconds`. */
const step = (body: ItemBody & Partial<Item>, seconds = 0): Event =>
  itemEvent({ startedAtMs: 1_000, completedAtMs: 1_000 + seconds * 1000, ...body } as ItemBody & Partial<Item>);
const ran = (command: string, output: string, more: Partial<Item> = {}, seconds = 4) =>
  step({ type: "command", command, output, outputTruncated: false, failedOutput: more.status === "failed", ...more } as ItemBody & Partial<Item>, seconds);
const looked = (path: string) => step({ type: "file_read", path });
const searched = (query: string, kind: "grep" | "web" = "grep") => step({ type: "search", kind, queries: [query], results: [] });
const edited = (path: string, diff: string) => {
  const lines = diff.split("\n");
  return step({
    type: "file_change",
    path,
    changes: [{ path, kind: "update", diff }],
    diff,
    additions: lines.filter((line) => line.startsWith("+")).length,
    deletions: lines.filter((line) => line.startsWith("-")).length,
  });
};
const todos = (steps: [text: string, status: "completed" | "running" | "pending"][], explanation?: string): Event =>
  step({ type: "todo_list", explanation, steps: steps.map(([text, status], at) => ({ id: `${at}`, text, status, depth: 0 })) });

const usage: Event = ["usage", { usage: { inputUncached: 2_140, inputCached: 61_300, cacheWrite: 4_800, output: 1_920, reasoning: 640, total: 70_160, contextUsed: 68_240, contextWindow: 200_000, costUsd: 0.12 } }];

function turn(id: string, prompt: string, minutes: number, status: TurnStatus, events: Event[]): ConversationTurn {
  const start = Date.now() - minutes * minute;
  const made = withEvents(newTurn(id, prompt, start), [["running", { model: "opus-5.6" }], ...events, usage], status);
  return { ...made, events: made.events.map((event, index) => ({ ...event, timestamp: new Date(start + index * 4_000).toISOString() })) };
}

/** A conversation with nothing in it. */
export const blank = (id: string, workspaceId: string, computerId: string, engine: EngineId): Conversation => ({
  id,
  workspace_id: workspaceId,
  device_id: computerId,
  engine_id: engine,
  title: "",
  status: "idle",
  revision: 1,
  created_at: ago(0),
  updated_at: ago(0),
  turns: [],
  queued: [],
});

export const waits = (conversation: Conversation, text: string, attachments: QueuedAttachment[] = []): QueuedMessage => ({
  id: newId(),
  sessionId: conversation.id,
  computerId: conversation.device_id,
  fromDeviceId: "phone",
  op: "conversation.message",
  state: "waiting",
  createdAt: ago(0),
  text,
  attachments,
});

function talk(
  id: string,
  title: string,
  workspaceId: string,
  engine: EngineId,
  minutes: number,
  turns: ConversationTurn[],
  more: Partial<Conversation> = {},
): Conversation {
  const computerId = workspaces.find((item) => item.id === workspaceId)?.computerId ?? "";
  return {
    ...blank(id, workspaceId, computerId, engine),
    title,
    status: turns.at(-1)?.status ?? "idle",
    updated_at: ago(minutes),
    turns,
    ...more,
  };
}

/** The sample whose first reading fails, to see what a lost connection looks like. */
export const unreadable = "a11y";

const promoReply = `The discount was taken off **before** VAT, so EU orders were taxed on the lower price.

## What changed

1. \`applyPromo\` works out the region first
2. The promo is taken off the taxed total

| Country | Before | After |
| --- | ---: | ---: |
| Germany | €95.20 | €99.00 |
| France | €96.00 | €100.00 |
| Netherlands | €96.80 | €101.00 |

\`\`\`ts
const region = regionOf(order.address);
const taxed = withVat(order.subtotal, region);
return taxed - promo.amount;
\`\`\`

Orders outside the EU are unchanged. The rule is in [discount.ts](src/checkout/discount.ts).`;

export const conversations: Conversation[] = [
  talk(
    "promo",
    "Fix EU promo codes skipping tax",
    workspaceIds.storefront,
    "claude",
    2,
    [
      turn("promo", "Promo codes in the EU are skipping VAT. Find out why and fix it, with tests.", 14, "completed", [
        thought("The promo is applied in two places. I should check which one runs first for an EU address before I touch either."),
        searched("applyPromo"),
        looked("src/checkout/discount.ts"),
        looked("src/checkout/vat.ts"),
        ran("npm test -- discount", "FAIL src/checkout/discount.test.ts\n  ✕ keeps VAT on a discounted order (4 ms)\n\nTests: 1 failed, 22 passed", { status: "failed" }, 12),
        said("The order of the two steps is wrong. I'll fix that and cover it."),
        edited(
          "src/checkout/discount.ts",
          "@@ -14,4 +14,5 @@\n export function total(order: Order, promo: Promo) {\n-  const reduced = order.subtotal - promo.amount;\n-  return withVat(reduced, regionOf(order.address));\n+  const region = regionOf(order.address);\n+  const taxed = withVat(order.subtotal, region);\n+  return taxed - promo.amount;\n }",
        ),
        edited("src/checkout/discount.test.ts", `@@ -40,0 +41,31 @@\n${Array.from({ length: 31 }, (_, at) => `+  // case ${at + 1}`).join("\n")}`),
        ran("npm test -- discount", "PASS src/checkout/discount.test.ts\n\nTests: 31 passed, 31 total", { title: "Run the discount tests" }, 11),
        said(promoReply),
      ]),
      turn("promo", "Great. Open a PR.", 2, "needs_you", [
        ran("git commit -am 'fix: keep VAT on discounted EU orders'", "[fix/eu-promo 4be1c02] fix: keep VAT on discounted EU orders\n 2 files changed, 34 insertions(+), 2 deletions(-)", {}, 1),
        ["approval_request", { approval_id: "push", tool: "Bash", summary: "git push -u origin fix/eu-promo && gh pr create --fill" }],
      ]),
    ],
    { branch: "fix/eu-promo", added: 34, removed: 2 },
  ),
  talk(
    "currency",
    "Show prices in the shopper's currency",
    workspaceIds.currency,
    "claude",
    6,
    [
      turn("currency", "Show prices in the shopper's own currency.", 6, "needs_you", [
        looked("src/checkout/price.tsx"),
        searched("formatPrice"),
        step({
          type: "input_request",
          status: "waiting",
          requestId: "currency-ask",
          questions: [
            {
              id: "rates",
              header: "Rates",
              question: "Where should exchange rates come from?",
              multiple: false,
              freeText: true,
              options: [
                { label: "Daily rates from the ECB", description: "Free. They change once a day." },
                { label: "Your payment provider", description: "Matches what the shopper is charged." },
              ],
            },
            {
              id: "currencies",
              header: "Currencies",
              question: "Which currencies should it start with?",
              multiple: true,
              freeText: false,
              options: [{ label: "Euro" }, { label: "British pound" }, { label: "Japanese yen" }, { label: "Swiss franc" }],
            },
          ],
        }),
      ]),
    ],
    { branch: "feat/currency" },
  ),
  talk(
    "offline",
    "Read notes without a connection",
    workspaceIds.notes,
    "claude",
    9,
    [
      turn("offline", "Plan how notes can be read and edited without a connection.", 9, "needs_you", [
        looked("app/sync.ts"),
        looked("app/store.ts"),
        step({
          type: "proposed_plan",
          status: "waiting",
          planId: "offline-plan",
          streaming: false,
          review: { state: "waiting", requestId: "offline-review" },
          markdown:
            "# Keep notes on the device\n\nNotes are saved on the device first and sent when there is a connection.\n\n## Steps\n\n1. Save every note in SQLite as it is typed\n2. Keep a list of changes that haven't been sent\n3. Send them in order when the connection is back\n4. When both sides changed a note, keep both and mark the older one\n\n## Risks\n\n- The first sync of a large library takes a few minutes\n- Pictures stay online until they are opened once\n\n## Checks\n\n- Turn off the network, edit 20 notes, turn it on\n- Edit the same note on two devices",
        }),
      ]),
    ],
    { branch: "offline-notes" },
  ),
  talk(
    "retry",
    "Retry failed webhook deliveries",
    workspaceIds.api,
    "codex",
    0,
    [
      turn("retry", "Add retries with backoff to webhook delivery. Give up after 24 hours.", 7, "running", [
        looked("internal/webhook/deliver.go"),
        edited("internal/webhook/deliver.go", "@@ -30,1 +30,6 @@\n-\treturn send(ctx, hook)\n+\twait := 30 * time.Second\n+\tfor time.Since(start) < 24*time.Hour {\n+\t\tif err = send(ctx, hook); err == nil {\n+\t\t\treturn nil\n+\t\t}"),
        said("Retries now start at 30 seconds and double up to an hour. I'm checking them against a real queue."),
        step({ type: "subagent", status: "completed", subagentId: "docs", title: "Update the webhook docs", prompt: "Update the webhook docs", result: "Added a section on retries." }),
        step({ type: "subagent", status: "running", completedAtMs: null, subagentId: "load", title: "Measure the queue under load", prompt: "Measure the queue under load" }),
        todos([
          ["Retry with backoff", "completed"],
          ["Give up after 24 hours", "completed"],
          ["Run the integration tests", "running"],
          ["Update the changelog", "pending"],
        ]),
        itemEvent({
          type: "command",
          status: "running",
          startedAtMs: Date.now() - 48_000,
          command: "go test ./internal/webhook -run Integration",
          title: "Run the integration tests",
          output: "=== RUN   TestIntegrationRetry\n=== RUN   TestIntegrationGiveUp",
          outputTruncated: false,
          failedOutput: false,
        }),
      ]),
    ],
    { branch: "feat/webhook-retry", added: 5, removed: 1 },
  ),
  talk("search", "Make note search feel instant", workspaceIds.notes, "claude", 4, [
    turn("search", "Search takes over a second on 10k notes. Get it under 100 ms.", 4, "running", [
      thought("Two layouts could work here. A single index is simpler, but writes get slower."),
      looked("app/search.ts"),
    ]),
  ]),
  talk("deps", "Update dependencies", workspaceIds.storefront, "codex", 60, [
    turn("deps", "Update dependencies one at a time and run the tests after each.", 60, "failed", [
      ran("npm outdated", "14 packages", {}, 2),
      said("I updated 6 of 14 packages. The tests pass after each one."),
      ["failed", { error: "You've reached your usage limit. It resets at 3:00 PM." }],
    ]),
  ], { branch: "chore/deps" }),
  talk(unreadable, "Audit checkout for VoiceOver", workspaceIds.storefront, "gemini", 180, [
    turn(unreadable, "Audit the checkout page for VoiceOver problems.", 180, "completed", [
      searched("aria-label"),
      said("Five buttons had no label. All five are fixed.\n\n- [x] Remove item\n- [x] Apply code\n- [x] Edit address\n- [x] Change card\n- [x] Close"),
    ]),
  ]),
  talk("lint", "Clean up lint warnings", workspaceIds.api, "agy", 300, [
    turn("lint", "Clean up the lint warnings.", 300, "canceled", [
      edited("internal/orders/total.go", "@@ -1,1 +1,1 @@\n-var x = 1\n+const x = 1"),
      said("I fixed the first of 9 files."),
      ["canceled", {}],
    ]),
  ]),
  talk("backup", "Move nightly backups to R2", workspaceIds.infra, "claude", 1500, [
    turn("backup", "Move the nightly backups to R2.", 1500, "completed", [
      edited("backup/nightly.sh", "@@ -3,1 +3,1 @@\n-rsync /data backup:/data\n+rclone copy /data r2:backups"),
      said("The script is ready to test on the tower."),
    ]),
  ], { branch: "backups-r2" }),
  talk("empty", "New conversation", workspaceIds.notes, "codex", 2000, []),
  // What Bots were asked, and what they did on their schedules.
  talk("thread-triage", "Triage", "bot:triage", "claude", 200, [
    turn("thread-triage", "How many issues are about promo codes?", 1600, "completed", [
      searched("promo code", "web"),
      said("Six are open. Four are the same VAT problem, so I linked them to **EU promo codes skip tax** and raised that one to high."),
    ]),
    turn("thread-triage", "Sort every issue opened since yesterday.", 200, "completed", [
      ran("gh issue list --state open --search 'created:>=yesterday'", "14 issues", {}, 2),
      todos([
        ["Read each new issue", "completed"],
        ["Link duplicates", "completed"],
        ["Set area and priority", "completed"],
      ]),
      said("I sorted 14 new issues.\n\n- **3 high**: checkout fails with an expired card, orders are charged twice, search is empty on Safari\n- **9 normal**\n- **2 duplicates**, linked to the first report"),
    ]),
  ], { device_id: "mini" }),
  talk("thread-release", "Release notes", "bot:release", "codex", 60 * 24 * 3, [
    turn("thread-release", "Write up what shipped this week.", 60 * 24 * 3, "completed", [
      ran("git log --since='1 week ago' --oneline", "23 commits", {}, 1),
      said("**Fixed** EU orders with a promo code now include VAT.\n\n**New** The address form fills in the city from the postcode.\n\n**Faster** Product pages load about 30% sooner on phones."),
    ]),
  ], { device_id: "tower" }),
];
conversations.find((item) => item.id === "backup")?.queued.push(
  ...["Run it once by hand and tell me how long it takes."].map((text) => waits(blank("backup", workspaceIds.infra, "tower", "claude"), text)),
);
