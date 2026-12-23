import type { AppRequests } from "@misty/work/host/app_requests";
import type { ChangedPath, DiffSource, RepositoryRequests, ReviewThread } from "@misty/work/git/repository_requests";
import type { ForgeIssue, ForgePullRequest, GitCommitItem, GitDiffFile, WorkingDiffScope } from "@misty/work/git/repository_types";
import { bothSidesChanged } from "@misty/work/git/working_tree";
import type { IssueTemplates } from "@misty/work/git/issue_draft";
import { resolveBlocks, type CheckJob, type CommentReaction, type ItemField, type ReviewerPerson } from "@misty/ui/review";
import { Refused } from "@misty/work/host/refused";
import { createTwoFilesPatch } from "diff";
import { workspaceIds } from "./sample_ids";

// Invented repositories that answer like the Misty app does. Delete this file when the real client lands.

/** A file as its last commit, the next commit and the folder have it. */
type Kept = { base?: string; head?: string; index?: string; work?: string; conflict?: boolean };
type Repository = {
  branch: string;
  ahead: number;
  behind: number;
  files: Record<string, Kept>;
  commits: GitCommitItem[];
  pulls: ForgePullRequest[];
  issues: ForgeIssue[];
  threads: ReviewThread[];
  /** The first push is turned away, to see what that looks like. */
  refusesPush?: boolean;
};

const hour = 3_600_000;
const ago = (hours: number) => new Date(Date.now() - hours * hour).toISOString();
const sha = (seed: number) => ((seed * 7919 + 104729) % 0xfffffff).toString(16).padStart(7, "0").repeat(6).slice(0, 40);
const lines = (...text: string[]) => `${text.join("\n")}\n`;

const promo = lines(
  'import { taxFor, type Region } from "../payments/tax";',
  "",
  "export type Promo = { code: string; percent: number };",
  "",
  "/** The total a customer pays, with their promo code taken off. */",
  "export function applyPromo(total: number, promo: Promo, region: Region) {",
  "  const discount = total * (promo.percent / 100);",
  "  const lowered = total - discount;",
  "  return lowered + taxFor(lowered, region);",
  "}",
  "",
  "export function isExpired(promo: Promo & { ends?: string }) {",
  "  return promo.ends ? Date.parse(promo.ends) < Date.now() : false;",
  "}",
);
const promoNow = promo
  .replace("  const discount = total * (promo.percent / 100);\n  const lowered = total - discount;\n  return lowered + taxFor(lowered, region);", "  const taxed = total + taxFor(total, region);\n  // EU law taxes the full price, so the promo comes off last.\n  const discount = total * (promo.percent / 100);\n  return taxed - discount;")
  .replace("customer pays", "customer in any region pays");
const words = (shift: number) => `{\n${Array.from({ length: 420 }, (_, at) => `  "checkout.message.${at + 1}": "Nachricht ${at % 9 ? at + 1 : at + 1 + shift}"`).join(",\n")}\n}\n`;
const conflicted = lines(
  'import Stripe from "stripe";',
  "",
  "export const stripe = new Stripe(process.env.STRIPE_KEY, {",
  "<<<<<<< HEAD",
  '  apiVersion: "2026-10-01",',
  "=======",
  '  apiVersion: "2026-11-15",',
  "  maxNetworkRetries: 3,",
  ">>>>>>> origin/main",
  "});",
  "",
  "export const webhookTolerance = 300;",
);
const stripeBefore = conflicted.replace(/<{7}[^]*>{7} origin\/main\n/, '  apiVersion: "2026-10-01",\n');

const commit = (at: number, subject: string, author: string, hours: number, body = ""): GitCommitItem => ({
  sha: sha(at),
  shortSha: sha(at).slice(0, 7),
  subject,
  author,
  dateIso: ago(hours),
  body,
  parentIds: [sha(at + 1)],
});

const pull = (number: number, title: string, more: Partial<ForgePullRequest>): ForgePullRequest => ({
  number,
  title,
  state: "OPEN",
  author: "mira",
  headRef: `mira/${number}`,
  baseRef: "main",
  headSha: sha(number),
  mergeState: "CLEAN",
  url: `https://github.com/acme/storefront/pull/${number}`,
  isDraft: false,
  createdAt: ago(30),
  updatedAt: ago(3),
  additions: 48,
  deletions: 12,
  changedFiles: 3,
  checks: [],
  labels: [],
  ...more,
});

const issue = (number: number, title: string, more: Partial<ForgeIssue> = {}): ForgeIssue => ({
  number,
  title,
  state: "OPEN",
  author: "mira",
  url: `https://github.com/acme/storefront/issues/${number}`,
  labels: [],
  createdAt: ago(200),
  updatedAt: ago(3),
  ...more,
});

const storefront: Repository = {
  branch: "fix/eu-promo",
  ahead: 2,
  behind: 1,
  files: {
    "src/checkout/promo.ts": { base: promo, head: promo, index: promo, work: promoNow },
    "src/checkout/summary.tsx": {
      base: lines("export function Summary({ total }: { total: string }) {", "  return <p>{total}</p>;", "}"),
      head: lines("export function Summary({ total }: { total: string }) {", "  return <p>{total}</p>;", "}"),
      index: lines("export function Summary({ total, promo }: { total: string; promo?: string }) {", "  return (", "    <p>", '      {total} {promo ? <small>with {promo}</small> : null}', "    </p>", "  );", "}"),
      work: lines("export function Summary({ total, promo }: { total: string; promo?: string }) {", "  return (", "    <p>", '      {total} {promo ? <small>with {promo}</small> : null}', "    </p>", "  );", "}"),
    },
    "src/locales/de.json": { base: words(0), head: words(0), index: words(1), work: words(2) },
    "src/payments/stripe.ts": { base: stripeBefore, head: stripeBefore, index: stripeBefore, work: conflicted, conflict: true },
    "src/checkout/promo.test.ts": {
      work: lines('import { expect, it } from "vitest";', 'import { applyPromo } from "./promo";', "", 'it("taxes the full price in the EU", () => {', '  expect(applyPromo(100, { code: "TEN", percent: 10 }, "DE")).toBe(109);', "});"),
    },
    "docs/old-tax-notes.md": { base: "# Tax notes\n\nMoved to the wiki.\n", head: "# Tax notes\n\nMoved to the wiki.\n", index: "# Tax notes\n\nMoved to the wiki.\n" },
  },
  commits: [
    commit(1, "fix(checkout): look the region up before the promo", "Ada Winters", 2, "EU orders were taxed on the lowered price."),
    commit(2, "test(checkout): cover every EU country", "Ada Winters", 5),
    commit(3, "feat(payments): retry a webhook that timed out", "Mira Okafor", 26),
    commit(4, "chore: update Stripe", "Mira Okafor", 31),
    ...Array.from({ length: 60 }, (_, at) => commit(5 + at, `refactor(cart): tidy step ${60 - at}`, at % 3 ? "Ada Winters" : "Leo Brandt", 40 + at * 9)),
  ],
  pulls: [
    pull(218, "Retry webhooks that time out", {
      reviewDecision: "REVIEW_REQUIRED",
      labels: ["payments", "bug"],
      labelColors: { payments: "0e8a16" },
      body: "Stripe gives up after **10 seconds**. This retries three times with a growing wait.\n\n- [x] Retries\n- [x] Tests\n- [ ] Alert when all three fail",
      checks: [
        { name: "test", status: "completed", providerStatus: "FAILURE", url: "https://github.com/acme/storefront/actions/runs/1" },
        { name: "lint", status: "completed", providerStatus: "SUCCESS", url: null },
        { name: "preview", status: "in_progress", providerStatus: "IN_PROGRESS", url: null },
      ],
      reviewComments: [{ id: "c1", author: "leo", body: "Can we make the wait a setting?", createdAt: ago(4) }],
    }),
    pull(215, "Show the promo in the summary", { author: "ada", reviewDecision: "APPROVED", checks: [{ name: "test", status: "completed", providerStatus: "SUCCESS", url: null }], updatedAt: ago(20) }),
    pull(211, "Try a one-page checkout", { author: "leo", isDraft: true, mergeState: "DIRTY", updatedAt: ago(70) }),
    pull(209, "Update Stripe", { state: "MERGED", updatedAt: ago(90), checks: [{ name: "test", status: "completed", providerStatus: "SUCCESS", url: null }] }),
    pull(204, "Move prices to the edge", { state: "CLOSED", author: "leo", updatedAt: ago(200) }),
  ],
  issues: [
    issue(231, "Promo codes vanish when the region changes", {
      labels: ["bug", "checkout"],
      labelColors: { bug: "d73a4a" },
      assignees: ["mira"],
      body: "1. Add a promo code\n2. Change the region to **Germany**\n\nThe code is gone and the total jumps back up.",
      comments: [
        { id: "ic1", author: "leo", body: "I can see this on staging too.", createdAt: ago(9) },
        { id: "ic2", author: "you", body: "It only happens when tax is included in the price.", createdAt: ago(3) },
      ],
    }),
    issue(228, "Let people pay with a bank transfer", { author: "ada", labels: ["enhancement"], updatedAt: ago(30) }),
    issue(224, "Slow first load on older phones", { author: "leo", labels: ["performance", "mobile", "help wanted", "checkout"], updatedAt: ago(80) }),
    issue(219, "Typo on the receipt", { state: "CLOSED", labels: ["bug"], updatedAt: ago(120) }),
  ],
  threads: [
    {
      id: "t1",
      path: "src/payments/webhook.ts",
      line: 14,
      resolved: false,
      hunk: "@@ -10,6 +10,9 @@ export async function deliver\n   const sent = await post(event);\n+  if (sent.timedOut) return retry(event);\n   return sent;",
      comments: [
        { id: "1", author: "leo", body: "What stops this from retrying forever?", createdAt: ago(6) },
        { id: "2", author: "mira", body: "`retry` counts and stops at three.", createdAt: ago(5) },
      ],
    },
    { id: "t2", path: "src/payments/retry.ts", start: 3, line: 8, resolved: true, comments: [{ id: "3", author: "ada", body: "Nice and small.", createdAt: ago(8) }] },
  ],
};

const orders: Repository = {
  branch: "main",
  ahead: 0,
  behind: 0,
  refusesPush: true,
  files: {
    "cmd/orders/main.go": { base: "package main\n", head: "package main\n", index: "package main\n", work: 'package main\n\nimport "log"\n\nfunc main() {\n\tlog.Println("orders")\n}\n' },
    "internal/export/csv.go": { work: "package export\n\n// Rows writes orders as CSV.\nfunc Rows() {}\n" },
  },
  commits: storefront.commits.slice(4, 12),
  pulls: [],
  issues: [],
  threads: [],
};

const repositories: Record<string, Repository> = { [workspaceIds.storefront]: storefront, [workspaceIds.api]: orders };
/** Gives a new checkout a repository of its own, with the commits of the one it came from. */
export function checkOut(workspace: string, branch: string, from?: string) {
  const { commits = [], pulls = [], issues = [] } = repositories[from ?? ""] ?? {};
  repositories[workspace] = { branch, ahead: 0, behind: 0, files: {}, commits: from ? [...commits] : storefront.commits.slice(9), pulls, issues, threads: [] };
}
checkOut(workspaceIds.currency, "feat/currency", workspaceIds.storefront);
export const sampleBranch = (workspace: string) => repositories[workspace]?.branch;

const branch = (name: string, remote = false, occupied = false) => ({ name: remote ? `origin/${name}` : name, localName: name, remote, occupied, oid: sha(name.length * 31 + (remote ? 1 : 0)) });
/** What is checked out in another workspace here is occupied, as Git has it. */
const branchesOf = (current: string) => {
  const names = ["main", "fix/eu-promo", "feat/currency", "chore/deps", "release/2026.12"];
  const out = new Set(["fix/eu-promo", "feat/currency"]);
  return [
    ...new Set([current, ...names]).values().map((name) => branch(name, false, name !== current && out.has(name))),
    ...["main", "fix/eu-promo", "theo/address-form", "mira/218"].map((name) => branch(name, true)),
  ];
};
const repository = ({ workspace }: { workspace: string }) => {
  const found = repositories[workspace];
  if (!found) throw new Error("This workspace’s folder isn’t a Git repository.");
  return found;
};

const sides: Record<WorkingDiffScope, [keyof Kept & ("base" | "head" | "index"), "index" | "work"]> = {
  all: ["head", "work"],
  staged: ["head", "index"],
  unstaged: ["index", "work"],
  base: ["base", "work"],
};

function between(path: string, before?: string, after?: string): GitDiffFile | undefined {
  if (before === after) return undefined;
  const patch = createTwoFilesPatch(before === undefined ? "/dev/null" : `a/${path}`, after === undefined ? "/dev/null" : `b/${path}`, before ?? "", after ?? "", undefined, undefined, { context: 3 });
  const rows = patch.split("\n").slice(4);
  return { path, patch, added: rows.filter((row) => row.startsWith("+")).length, removed: rows.filter((row) => row.startsWith("-")).length };
}

const present = <T,>(item: T | undefined): item is T => item !== undefined;
const workingFiles = ({ files }: Repository, scope: WorkingDiffScope) => {
  const [from, to] = sides[scope];
  return Object.entries(files).map(([path, file]) => between(path, file[from], file[to])).filter(present);
};
const committedFiles = [
  between("src/payments/retry.ts", undefined, lines("const most = 3;", "", "export async function retry(event: Event, tried = 0) {", "  if (tried >= most) return undefined;", "  await wait(2 ** tried * 1000);", "  return deliver(event, tried + 1);", "}")),
  between("src/payments/webhook.ts", lines("export async function deliver(event: Event) {", "  const sent = await post(event);", "  return sent;", "}"), lines("export async function deliver(event: Event, tried = 0) {", "  const sent = await post(event);", "  if (sent.timedOut) return retry(event, tried);", "  return sent;", "}")),
].filter(present);

const filesOf = (repo: Repository, source: DiffSource) => (source.kind === "working" ? workingFiles(repo, source.scope) : committedFiles);
const withoutLines = (files: GitDiffFile[]): ChangedPath[] => files.map(({ patch: _patch, ...file }) => file);

const letter = (before?: string, after?: string) => (before === undefined ? "A" : after === undefined ? "D" : "M");
function statusOf({ files, branch, ahead, behind }: Repository) {
  const each = Object.entries(files);
  return {
    hasRemotes: true,
    branch,
    upstream: `origin/${branch}`,
    ahead,
    behind,
    staged: each.filter(([, file]) => file.head !== file.index).map(([path, file]) => ({ path, status: letter(file.head, file.index) })),
    unstaged: each.filter(([, file]) => file.conflict || (file.index !== undefined && file.index !== file.work)).map(([path, file]) => ({ path, status: file.conflict ? "U" : letter(file.index, file.work) })),
    untracked: each.filter(([, file]) => file.head === undefined && file.index === undefined && file.work !== undefined).map(([path]) => path),
  };
}

const onPull = (args: { workspace: string; number: number }) => {
  const found = repository(args).pulls.find((item) => item.number === args.number);
  if (!found) throw new Error("This pull request isn’t in that list anymore.");
  return found;
};
const threadsOf = (args: { workspace: string; number: number }) => (args.number === 218 ? repository(args).threads : []);

const onIssue = (args: { workspace: string; number: number }) => {
  const found = repository(args).issues.find((item) => item.number === args.number);
  if (!found) throw new Error("This issue isn’t in that list anymore.");
  return found;
};
/** An issue's number is never a pull request's too. */
const onItem = (args: { workspace: string; number: number }) => repository(args).issues.find((item) => item.number === args.number) ?? onPull(args);
/** Changes with every change to an item, so a stale one is refused as the provider would. */
const revision = "a".repeat(64);
const viewer = { id: 1, name: "you" };
const choices: Record<ItemField, string[]> = {
  labels: ["bug", "checkout", "enhancement", "help wanted", "mobile", "payments", "performance"],
  assignees: ["ada", "leo", "mira", "you"],
};
const entry = (field: ItemField, name: string) => ({ id: choices[field].indexOf(name) + 1 || 90 + name.length, name });
const namesOf = (args: { workspace: string; number: number }, field: ItemField) => (onItem(args) as ForgeIssue)[field] ?? [];
const reactionsTo: Record<string, CommentReaction[]> = { ic1: [{ content: "+1", count: 2, viewerHasReacted: false }], "231": [{ content: "eyes", count: 1, viewerHasReacted: true }] };
const askedToReview: Record<number, ReviewerPerson[]> = { 218: [{ id: 2, login: "leo" }] };
const reviewers = [{ id: 3, login: "ada" }, { id: 2, login: "leo" }, { id: 5, login: "sam" }, { id: 9, login: "acme/payments" }];
const checkJobs: CheckJob[] = [
  { id: 41, name: "unit", state: "failure", failedSteps: ["Run tests"] },
  { id: 42, name: "browser", state: "success", failedSteps: [] },
];
const templates: IssueTemplates = {
  viewer: "you",
  revision,
  blankIssuesEnabled: true,
  templates: [{ key: "bug", name: "Bug report", about: "Something doesn’t work", title: "", body: "**What happened**\n\n**What you expected**\n", labels: ["bug"], assignees: [] }],
};

export const repositorySamples: { [Op in keyof RepositoryRequests]: (args: AppRequests[Op]["args"]) => AppRequests[Op]["answer"] } = {
  "git.changes": ({ scope, ...args }) => {
    const repo = repository(args);
    const status = statusOf(repo);
    const read = (side: WorkingDiffScope) => withoutLines(workingFiles(repo, side));
    const both = bothSidesChanged(status, scope);
    return { status, base: "main", forge: "github", files: read(scope), ...(both ? { staged: read("staged"), unstaged: read("unstaged") } : {}) };
  },
  "git.diff": ({ source, path, ...args }) => {
    const files = filesOf(repository(args), source);
    return { files: path === undefined ? withoutLines(files) : files.filter((file) => file.path === path) };
  },
  "git.commits": ({ limit, offset = 0, ...args }) => ({ commits: repository(args).commits.slice(offset, offset + limit) }),
  "git.stage": ({ paths, undo, ...args }) => {
    const { files } = repository(args);
    for (const path of paths.length ? paths : Object.keys(files)) {
      const file = files[path];
      if (file) Object.assign(file, undo ? { index: file.head } : { index: file.work, conflict: false });
    }
    return {};
  },
  "git.discard": ({ path, ...args }) => {
    const { files } = repository(args);
    const file = files[path];
    if (file?.index === undefined) delete files[path];
    else file.work = file.index;
    return {};
  },
  "git.commit": ({ message, push, selection, ...args }) => {
    const repo = repository(args);
    for (const file of Object.values(repo.files)) {
      if (selection === "all") file.index = file.work;
      file.head = file.index;
    }
    repo.commits.unshift({ ...commit(900 + repo.commits.length, message.split("\n", 1)[0] ?? message, "You", 0, message.split("\n").slice(1).join("\n").trim()) });
    repo.ahead += 1;
    if (!push) return {};
    if (repo.refusesPush) {
      repo.refusesPush = false;
      return { pushError: "! [rejected] main -> main (fetch first)\nUpdates were rejected because the remote contains work that you do not have locally." };
    }
    repo.ahead = 0;
    return {};
  },
  "git.push": (args) => {
    repository(args).ahead = 0;
    return {};
  },
  "git.pull": (args) => {
    repository(args).behind = 0;
    return {};
  },
  "git.conflict": ({ path, ...args }) => {
    const file = repository(args).files[path];
    if (!file?.conflict) throw new Error("This conflict changed. Refresh changes before resolving it.");
    return { revision: "1", kind: "both_modified", text: file.work ?? null };
  },
  "git.conflict.resolve": ({ path, choices, ...args }) => {
    const file = repository(args).files[path];
    if (!file) throw new Error("This conflict changed. Refresh changes before resolving it.");
    file.work = choices ? resolveBlocks(file.work ?? "", choices) : file.work;
    Object.assign(file, { index: file.work, conflict: false });
    return {};
  },
  "git.branches": (args) => {
    const { branch: current } = repository(args);
    return { current, upstream: `refs/remotes/origin/${current}`, head: sha(1), branches: branchesOf(current) };
  },
  "git.switch": ({ change, ...args }) => {
    const repo = repository(args);
    if (Object.values(repo.files).some((file) => file.conflict)) throw new Refused("Resolve the conflicts in this checkout before you switch branches.");
    repo.branch = change.kind === "remote" ? change.name.replace("origin/", "") : change.name;
    return {};
  },
  "pulls.list": ({ filter, ...args }) => ({
    pulls: repository(args).pulls.filter((item) => filter === "all" || item.state.toLowerCase() === filter),
  }),
  "pulls.get": onPull,
  "pulls.create": ({ title, body, base, draft, ...args }) => {
    const repo = repository(args);
    repo.pulls.unshift(pull(220 + repo.pulls.length, title, { body, baseRef: base ?? "main", headRef: repo.branch, isDraft: draft, author: "you", createdAt: ago(0), updatedAt: ago(0) }));
    return {};
  },
  "pulls.comment": ({ body, ...args }) => {
    const item = onPull(args);
    item.reviewComments = [...(item.reviewComments ?? []), { id: `${Date.now()}`, author: "you", body, createdAt: ago(0) }];
    return {};
  },
  "pulls.review": ({ event, ...args }) => {
    if (event !== "comment") onPull(args).reviewDecision = event === "approve" ? "APPROVED" : "CHANGES_REQUESTED";
    return {};
  },
  "pulls.change": ({ change, ...args }) => {
    const item = onPull(args);
    if (change === "close") item.state = "CLOSED";
    if (change === "reopen") item.state = "OPEN";
    if (change === "draft" || change === "ready") item.isDraft = change === "draft";
    if (change === "disable-auto") item.autoMerge = false;
    return {};
  },
  "pulls.merge.options": () => ({ viewerDefaultMergeMethod: "SQUASH", mergeCommitAllowed: false, squashMergeAllowed: true, rebaseMergeAllowed: true, viewerPermission: "ADMIN" }),
  "pulls.merge": ({ auto, ...args }) => {
    Object.assign(onPull(args), auto ? { autoMerge: true } : { state: "MERGED" });
    return {};
  },
  "pulls.checkout": (args) => {
    const repo = repository(args);
    if (Object.values(repo.files).some((file) => file.head !== file.work)) throw new Error("Your local changes would be overwritten by checkout. Commit or discard them first.");
    repo.branch = onPull(args).headRef;
    return {};
  },
  "pulls.threads": (args) => ({ threads: threadsOf(args), next: null }),
  "pulls.thread": ({ thread, action, ...args }) => {
    const found = threadsOf(args).find((item) => item.id === thread);
    if (action.kind === "reply") found?.comments.push({ id: `${Date.now()}`, author: "you", body: action.body, createdAt: ago(0) });
    else if (found) found.resolved = action.kind === "resolve";
    return {};
  },
  "pulls.reviewers": ({ number }) => {
    const requested = askedToReview[number] ?? [];
    return { viewer: { id: 1, login: "you" }, requested, candidates: reviewers.filter(({ id }) => !requested.some((one) => one.id === id)), hasMore: false, teamsAvailable: true };
  },
  "pulls.reviewer": ({ number, change: { action, person } }) => {
    const rest = (askedToReview[number] ?? []).filter(({ id }) => id !== person.id);
    askedToReview[number] = action === "request" ? [...rest, person] : rest;
    return {};
  },
  "pulls.check": ({ job = 41 }) => ({
    jobs: checkJobs,
    selected: job,
    viewer: { id: 1, login: "you" },
    excerpt: job === 41 ? { text: "✓ retries a webhook that timed out\n✗ gives up after three tries\n\n  expected 3 calls, got 4\n    at src/payments/retry.test.ts:41:18\n\n1 failed, 86 passed", truncated: true } : null,
    logUnavailable: job !== 41,
    hasMore: false,
  }),
  "pulls.check.rerun": ({ job }) => {
    const found = checkJobs.find((item) => item.id === job.id);
    if (found) Object.assign(found, { state: "in_progress", failedSteps: [] });
    return {};
  },
  "issues.list": ({ filter, ...args }) => ({
    issues: repository(args).issues.filter((item) => filter === "all" || item.state.toLowerCase() === filter).map(({ body: _body, comments: _comments, ...item }) => item),
  }),
  "issues.get": ({ filter, ...args }) => {
    const found = onIssue(args);
    if (filter !== "all" && found.state.toLowerCase() !== filter) throw new Refused("This issue isn’t in that list anymore.");
    return { ...found };
  },
  "issues.templates": () => ({ offered: templates }),
  "issues.create": ({ title, body, labels, from, ...args }) => {
    const { issues } = repository(args);
    issues.unshift(issue(240 + issues.length, title, { body, labels, assignees: from?.assignees, author: "you", createdAt: ago(0), updatedAt: ago(0) }));
    return { metadataApplied: true };
  },
  "issues.comment": ({ body, ...args }) => {
    const item = onIssue(args);
    item.comments = [...(item.comments ?? []), { id: `${Date.now()}`, author: "you", body, createdAt: ago(0) }];
    return {};
  },
  "issues.comment.change": ({ change, ...args }) => {
    const item = onIssue(args);
    item.comments = item.comments?.flatMap((comment) => (comment.id !== change.commentId ? comment : change.kind === "edit" ? { ...comment, body: change.body } : []));
    return {};
  },
  "issues.state": ({ state, ...args }) => {
    onIssue(args).state = state.toUpperCase();
    return {};
  },
  "issues.reactions": (args) => {
    const { title, state, author, number, body = "", comments = [] } = onIssue(args);
    return {
      title,
      state,
      rows: [{ id: `${number}`, author, body }, ...comments].map((row) => ({
        id: row.id,
        author: row.author,
        body: row.body,
        summary: { revision, viewer: "you", items: [...(reactionsTo[row.id] ?? [])] },
        canUpdate: row.author === "you",
        canDelete: row.author === "you",
      })),
    };
  },
  "issues.react": ({ change: { commentId, content, reacted } }) => {
    const before = reactionsTo[commentId] ?? [];
    const count = (before.find((item) => item.content === content)?.count ?? 0) + (reacted ? 1 : -1);
    reactionsTo[commentId] = [...before.filter((item) => item.content !== content), ...(count > 0 ? [{ content, count, viewerHasReacted: reacted }] : [])];
    return {};
  },
  "items.details": ({ duplicate, ...args }) => {
    const { number, title, body = "", state } = onItem({ ...args, number: duplicate ?? args.number });
    return { number, title, body, state: state.toLowerCase() === "open" ? "open" : "closed", viewer, revision };
  },
  "items.update": ({ update: { operation }, ...args }) => {
    const item = onItem(args);
    if (operation.action === "edit") Object.assign(item, { title: operation.title ?? item.title, body: operation.body ?? item.body });
    else item.state = operation.action === "reopen" ? "OPEN" : "CLOSED";
    return {};
  },
  "items.fields": ({ field, ...args }) => {
    const set = namesOf(args, field);
    return { viewer, revision, selected: set.map((name) => entry(field, name)), candidates: choices[field].filter((name) => !set.includes(name)).map((name) => entry(field, name)), hasMore: false };
  },
  "items.field": ({ change: { field, action, value }, ...args }) => {
    const rest = namesOf(args, field).filter((name) => name !== value.name);
    Object.assign(onItem(args), { [field]: action === "add" ? [...rest, value.name] : rest });
    return {};
  },
};

/** A file's text as its folder has it. */
export const sampleText = (workspace: string, path: string) => repositories[workspace]?.files[path]?.work ?? "";
