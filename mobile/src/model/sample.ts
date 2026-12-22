import type { Bot, Computer, Conversation, Workspace } from "./types";

// Invented content for designing the screens. Delete this file when the real client lands.

export const computers: Computer[] = [
  { id: "mbp", name: "MacBook Pro", online: true },
  { id: "mini", name: "Mac mini", online: true },
  { id: "tower", name: "Linux tower", online: false, lastSeen: "yesterday" },
];

export const workspaces: Workspace[] = [
  { id: "storefront", name: "storefront", computerId: "mbp" },
  { id: "api", name: "orders-api", computerId: "mini" },
  { id: "notes", name: "field-notes", computerId: "mbp" },
  { id: "infra", name: "infra", computerId: "tower" },
];

export const bots: Bot[] = [
  { id: "triage", name: "Triage", computerId: "mini", state: "done", detail: "Sorted 14 new issues" },
  { id: "release", name: "Release notes", computerId: "mini", state: "idle", detail: "Next run Friday at 9:00" },
];

export const conversations: Conversation[] = [
  {
    id: "promo",
    title: "Fix EU promo codes skipping tax",
    workspaceId: "storefront",
    branch: "fix/eu-promo",
    engine: "claude",
    state: "waiting",
    preview: "Wants to run a command",
    when: "2m",
    added: 40,
    removed: 3,
    items: [
      { id: "1", type: "user", text: "Promo codes in the EU are skipping VAT. Find out why and fix it, with tests." },
      {
        id: "2",
        type: "work",
        duration: "3m 12s",
        steps: [
          { id: "a", name: "Searched", target: "applyPromo", meta: "12 results" },
          { id: "b", name: "Read", target: "discount.ts" },
          { id: "c", name: "Ran", target: "npm test -- discount", meta: "1 failed", failed: true },
          { id: "d", name: "Edited", target: "discount.ts", meta: "+9 −3" },
          { id: "e", name: "Edited", target: "discount.test.ts", meta: "+31" },
          { id: "f", name: "Ran", target: "npm test -- discount", meta: "31 passed" },
        ],
      },
      {
        id: "3",
        type: "reply",
        text: "The discount was taken off before VAT, so EU orders were taxed on the lower price.\n\nI now work out the region first, then apply the promo to the taxed total. 8 new tests cover Germany, France and the Netherlands. Orders outside the EU are unchanged.",
      },
      { id: "4", type: "user", text: "Great. Open a PR." },
      {
        id: "5",
        type: "approval",
        approval: {
          id: "push",
          question: "Run this command?",
          subject: "git push -u origin fix/eu-promo && gh pr create --fill",
          reason: "Pushes 2 commits and opens a pull request on GitHub.",
        },
      },
    ],
  },
  {
    id: "retry",
    title: "Retry failed webhook deliveries",
    workspaceId: "api",
    branch: "feat/webhook-retry",
    engine: "codex",
    state: "working",
    preview: "Running the integration tests",
    when: "now",
    added: 58,
    removed: 11,
    items: [
      { id: "1", type: "user", text: "Add retries with backoff to webhook delivery. Give up after 24 hours." },
      {
        id: "2",
        type: "work",
        duration: "6m 40s",
        steps: [
          { id: "a", name: "Read", target: "deliver.go" },
          { id: "b", name: "Edited", target: "deliver.go", meta: "+58 −11" },
        ],
      },
      { id: "3", type: "reply", text: "Retries now start at 30 seconds and double up to an hour. I'm checking them against a real queue." },
      { id: "4", type: "working", text: "Running the integration tests" },
    ],
  },
  {
    id: "search",
    title: "Make note search feel instant",
    workspaceId: "notes",
    branch: "search-index",
    engine: "claude",
    state: "working",
    preview: "Comparing two index layouts",
    when: "4m",
    items: [
      { id: "1", type: "user", text: "Search takes over a second on 10k notes. Get it under 100 ms." },
      { id: "2", type: "working", text: "Comparing two index layouts" },
    ],
  },
  {
    id: "deps",
    title: "Update dependencies",
    workspaceId: "storefront",
    branch: "chore/deps",
    engine: "codex",
    state: "failed",
    preview: "Stopped: usage limit reached until 3:00 PM",
    when: "1h",
    items: [
      { id: "1", type: "user", text: "Update dependencies one at a time and run the tests after each." },
      { id: "2", type: "reply", text: "I updated 6 of 14 packages. The usage limit was reached, so the rest are waiting." },
    ],
  },
  {
    id: "a11y",
    title: "Audit checkout for VoiceOver",
    workspaceId: "storefront",
    engine: "gemini",
    state: "done",
    preview: "Found 5 unlabeled buttons and fixed them",
    when: "3h",
    items: [
      { id: "1", type: "user", text: "Audit the checkout page for VoiceOver problems." },
      { id: "2", type: "reply", text: "Five buttons had no label. All five are fixed." },
    ],
  },
  {
    id: "backup",
    title: "Move nightly backups to R2",
    workspaceId: "infra",
    branch: "backups-r2",
    engine: "claude",
    state: "idle",
    preview: "Waiting for Linux tower to come back online",
    when: "1d",
    items: [
      { id: "1", type: "user", text: "Move the nightly backups to R2." },
      { id: "2", type: "reply", text: "The script is ready to test on the tower." },
    ],
  },
];
