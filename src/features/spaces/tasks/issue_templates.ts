// T3 Code IssueTemplateList and GitHubIssueTracker (MIT © 2026 T3 Tools Inc.).
// The local GitHub identity and template policy are pinned again on submission.
import {
  apiSessionInvalidEvent,
  isAPISessionTransitioning,
  readAPIAccountId,
} from "@/api/client/session";
import {
  currentProfile,
  currentWindowId,
  onSpaceWindowSwitch,
  spaceWindow,
} from "@/features/app-windows";
import { invoke } from "@/native/invoke";
import { reviewThreadOwner } from "./inline_review_threads";

export interface IssueTemplate {
  key: string;
  name: string;
  about: string;
  title: string;
  body: string;
  labels: string[];
  assignees: string[];
}

export interface IssueTemplates {
  viewer: string;
  revision: string;
  blankIssuesEnabled: boolean;
  templates: IssueTemplate[];
}

interface Draft {
  revision: string;
  templateKey: string | null;
  title: string;
  body: string;
  labels: string[];
  assignees: string[];
}

const stale = "Reload this repository before creating an issue.";
const validText = (value: string) =>
  typeof value === "string" && value.trim() !== "" && !/[\p{Cc}\p{Bidi_Control}]/u.test(value);
const validList = (values: string[]) => Array.isArray(values) && values.every(validText);

function valid(page: IssueTemplates) {
  return (
    page &&
    validText(page.viewer) &&
    /^[a-f0-9]{64}$/.test(page.revision) &&
    typeof page.blankIssuesEnabled === "boolean" &&
    Array.isArray(page.templates) &&
    page.templates.length <= 100 &&
    page.templates.every(
      (t) =>
        t &&
        validText(t.key) &&
        validText(t.name) &&
        typeof t.about === "string" &&
        typeof t.title === "string" &&
        typeof t.body === "string" &&
        validList(t.labels) &&
        validList(t.assignees),
    ) &&
    new Set(page.templates.map((t) => t.key)).size === page.templates.length
  );
}

export function issueTemplateSource(folder: string, address: string, spaceId?: string) {
  const account = readAPIAccountId();
  const owner = reviewThreadOwner();
  const profile = currentProfile().id;
  const windowId = currentWindowId();
  const remote = address.replace(/\/$/, "").replace(/\.git$/i, "");
  const match = /^https:\/\/github\.com\/([\w.][\w.-]*)\/([\w.][\w.-]*)$/i.exec(remote);
  const current = () =>
    !isAPISessionTransitioning() &&
    owner === reviewThreadOwner() &&
    currentWindowId() === windowId &&
    (spaceWindow().spaceId ?? null) === (spaceId || null);
  if (
    !account ||
    !profile ||
    !windowId ||
    !folder ||
    !match ||
    match.slice(1).some((s) => /^\.{1,2}$/.test(s)) ||
    !current()
  )
    throw Error(stale);

  const target = { account, profile, windowId, spaceId: spaceId || null, folder, remote };
  let loaded: IssueTemplates | undefined;
  return {
    current,
    onInvalidate(clear: () => void) {
      const detach = onSpaceWindowSwitch(clear);
      window.addEventListener(apiSessionInvalidEvent, clear);
      return () => {
        detach();
        window.removeEventListener(apiSessionInvalidEvent, clear);
      };
    },
    async read() {
      if (!current()) throw Error(stale);
      const page = await invoke<IssueTemplates>("repo_github_issue_templates", { target });
      if (!current() || !valid(page)) throw Error(stale);
      loaded = page;
      return page;
    },
    async create(draft: Draft) {
      if (
        !current() ||
        !loaded ||
        draft.revision !== loaded.revision ||
        !(draft.templateKey === null
          ? loaded.blankIssuesEnabled
          : loaded.templates.some((t) => t.key === draft.templateKey))
      )
        throw Error(stale);
      const created = await invoke<{ metadataApplied: boolean }>("repo_github_create_issue", {
        target,
        draft,
      });
      if (!current() || typeof created?.metadataApplied !== "boolean")
        throw Error("Check GitHub to confirm creation before retrying.");
      return created;
    },
  };
}
