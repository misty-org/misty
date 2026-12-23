import type { AppRequests } from "@misty/work/host/app_requests";
import type { ChangedPath, DiffSource, RepositoryRequests, ReviewThread } from "@misty/work/git/repository_requests";
import type { ForgePullRequest, GitCommitItem, GitDiffFile, WorkingDiffScope } from "@misty/work/git/repository_types";
import { bothSidesChanged } from "@misty/work/git/working_tree";
import { resolveBlocks } from "@misty/ui/review";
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
  threads: [],
};

const repositories: Record<string, Repository> = { [workspaceIds.storefront]: storefront, [workspaceIds.api]: orders };
/** Gives a new checkout a repository of its own, with the commits of the one it came from. */
export function checkOut(workspace: string, branch: string, from?: string) {
  const { commits = [], pulls = [] } = repositories[from ?? ""] ?? {};
  repositories[workspace] = { branch, ahead: 0, behind: 0, files: {}, commits: from ? [...commits] : storefront.commits.slice(9), pulls, threads: [] };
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
};

/** A file's text as its folder has it. */
export const sampleText = (workspace: string, path: string) => repositories[workspace]?.files[path]?.work ?? "";
