// Orca github-item-dialog/edit-item-fields. Every candidate and delta stays
// Orca GitLab use-gitlab-details-editing and gitlab-item-dialog-state-actions.
// Checked against the current item, person, Space and checkout.
import type { FieldEntry, ItemField, ItemFieldSource } from "@misty/ui";
import {
  apiSessionInvalidEvent,
  isAPISessionTransitioning,
  readAPIAccountId,
} from "@/api/client/session";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { currentProfile, onSpaceWindowSwitch, spaceWindow } from "@/features/app-windows";
import { reviewThreadOwner } from "./inline_review_threads";

function valid(entry: FieldEntry, field: ItemField) {
  return (
    entry &&
    Number.isSafeInteger(entry.id) &&
    entry.id > 0 &&
    typeof entry.name === "string" &&
    entry.name.length > 0 &&
    entry.name.length <= 256 &&
    entry.name.trim() === entry.name &&
    !/[\p{Cc}\p{Bidi_Control}]/u.test(entry.name) &&
    !/^\.{1,2}$/.test(entry.name) &&
    (field === "labels" || (!entry.name.startsWith("-") && /^[\w.[\]-]+$/.test(entry.name)))
  );
}
function entries(rows: FieldEntry[], field: ItemField) {
  return (
    Array.isArray(rows) &&
    rows.every((e) => valid(e, field)) &&
    new Set(rows.map((r) => r.id)).size === rows.length &&
    new Set(rows.map((r) => r.name.toLowerCase())).size === rows.length
  );
}
const validPage = (n: number) => Number.isSafeInteger(n) && n >= 1 && n <= 100;
const failed = "Refresh the item before editing it.";

export function trackerFieldLookup(
  kind: "pr" | "issue",
  item: {
    number: number;
    state: string;
    url: string;
    headSha?: string | null;
    ciHeadSha?: string | null;
  },
  folder: string,
  address: string | null,
  spaceId: string | undefined,
  disabled: boolean,
  onStateChanged?: () => void,
): ItemFieldSource | undefined {
  const lab = /^https:\/\/gitlab\.com\//i.test(address ?? "");
  const state = lab && item.state.toLowerCase() === "opened" ? "open" : item.state.toLowerCase();
  if (
    disabled ||
    !folder ||
    !address ||
    (state !== "open" && !(kind === "issue" && state === "closed")) ||
    !Number.isSafeInteger(item.number) ||
    item.number < 1 ||
    !item.url
  )
    return;
  const remote = address.replace(/\/$/, "").replace(/\.git$/i, "");
  const match = /^https:\/\/(?:github|gitlab)\.com\/(.+)$/i.exec(remote);
  if (!match) return;
  const parts = match[1]!.split("/");
  if (
    parts.length < 2 ||
    (!lab && parts.length !== 2) ||
    parts.some((p) => !/^([\w.][\w.-]*)$/.test(p) || /^\.{1,2}$/.test(p))
  )
    return;
  const route = lab
    ? kind === "pr"
      ? "/-/merge_requests/"
      : "/-/issues/"
    : kind === "pr"
      ? "/pull/"
      : "/issues/";
  if (item.url.toLowerCase() !== (remote + route + item.number).toLowerCase()) return;
  const headSha = kind === "pr" ? ((lab ? item.ciHeadSha : item.headSha) ?? null) : null;
  if (kind === "pr" && (!headSha || !/^[a-f0-9]{40}$/i.test(headSha))) return;
  const fieldAllowed = (field: ItemField) =>
    state === "open" && !(lab && kind === "pr" && field === "assignees");
  const account = readAPIAccountId();
  if (!account || !currentProfile().id) return;
  const owner = reviewThreadOwner();
  const current = () =>
    !isAPISessionTransitioning() &&
    owner === reviewThreadOwner() &&
    (spaceWindow().spaceId ?? "") === (spaceId ?? "");
  if (!current()) return;
  const target = { account, folder, remote, url: item.url, number: item.number, headSha };
  const validDuplicate = (n: number) =>
    !lab &&
    kind === "issue" &&
    state === "open" &&
    Number.isSafeInteger(n) &&
    n > 0 &&
    n !== item.number;
  const revisionValid = (s: string) => typeof s === "string" && /^[0-9a-f]{64}$/.test(s);
  return {
    kind,
    provider: lab ? "GitLab" : "GitHub",
    state,
    key: JSON.stringify([owner, target, state]),
    item: parts.join("/") + (kind === "pr" ? (lab ? " MR !" : " PR #") : " issue #") + item.number,
    current,
    onInvalidate(clear) {
      const detach = onSpaceWindowSwitch(clear);
      window.addEventListener(apiSessionInvalidEvent, clear);
      return () => {
        detach();
        window.removeEventListener(apiSessionInvalidEvent, clear);
      };
    },
    changeComment:
      lab || kind !== "issue"
        ? undefined
        : async (change) => {
            if (!current() || !revisionValid(change.revision) || !change.commentId)
              throw Error(failed);
            await repositoryForgeAPI.changeIssueComment(target, change);
            if (!current()) throw Error(failed);
          },
    reactions:
      lab || kind !== "issue"
        ? undefined
        : async () => {
            if (!current()) throw Error(failed);
            const page = await repositoryForgeAPI.issueReactions(target);
            if (!current() || page.state.toLowerCase() !== state || !page.rows.length)
              throw Error(failed);
            return page;
          },
    react:
      lab || kind !== "issue"
        ? undefined
        : async ({ commentId, revision, content, reacted }) => {
            if (!current() || !revisionValid(revision) || !commentId) throw Error(failed);
            await repositoryForgeAPI.reactToIssue(target, {
              commentId,
              revision,
              content,
              reacted,
            });
            if (!current()) throw Error(failed);
          },
    async details(duplicate) {
      if (!current() || (duplicate !== undefined && !validDuplicate(duplicate)))
        throw Error(failed);
      const next = await repositoryForgeAPI.trackerDetails(target, duplicate);
      if (
        !current() ||
        next.number !== (duplicate ?? item.number) ||
        !revisionValid(next.revision) ||
        !valid(next.viewer, "assignees") ||
        !["open", "closed"].includes(next.state) ||
        (duplicate === undefined && next.state !== state) ||
        typeof next.title !== "string" ||
        !next.title ||
        next.title.length > 4096 ||
        typeof next.body !== "string" ||
        next.body.length > 524288
      )
        throw Error(failed);
      return next;
    },
    async update(change) {
      const { operation, viewer, revision } = change;
      if (!current() || !valid(viewer, "assignees") || !revisionValid(revision))
        throw Error(failed);
      if (operation.action !== "edit") {
        if (
          kind !== "issue" ||
          (operation.action === "reopen") !== (state === "closed") ||
          (operation.action !== "reopen" && (operation.action === "closeIssue") !== lab)
        )
          throw Error(failed);
        if (
          operation.action === "duplicate" &&
          (!validDuplicate(operation.number) || !revisionValid(operation.revision))
        )
          throw Error(failed);
      }
      await repositoryForgeAPI.updateTrackerDetails(target, change);
      if (!current()) throw Error(failed);
      if (operation.action !== "edit") onStateChanged?.();
    },
    async read(field, page) {
      if (!fieldAllowed(field) || !current() || !validPage(page)) throw Error(failed);
      const response = await repositoryForgeAPI.trackerFields(target, field, page);
      if (
        !current() ||
        !valid(response.viewer, "assignees") ||
        typeof response.revision !== "string" ||
        !response.revision ||
        response.revision.length > 64 ||
        !entries(response.selected, field) ||
        !entries(response.candidates, field) ||
        response.candidates.length > 50 ||
        typeof response.hasMore !== "boolean"
      )
        throw Error(failed);
      return response;
    },
    async change(change) {
      if (!fieldAllowed(change.field)) throw Error(failed);
      const { field, value, page, action, expected, viewer, revision } = change;
      if (
        !current() ||
        !validPage(page) ||
        !valid(viewer, "assignees") ||
        !entries(expected, field) ||
        !valid(value, field) ||
        !revision ||
        revision.length > 64 ||
        !(action === "remove"
          ? page === 1 &&
            expected.some((entry) => entry.id === value.id && entry.name === value.name)
          : action === "add" &&
            !expected.some(
              (entry) =>
                entry.id === value.id || entry.name.toLowerCase() === value.name.toLowerCase(),
            ))
      )
        throw Error(failed);
      await repositoryForgeAPI.changeTrackerField(target, change);
      if (!current()) throw Error(failed);
    },
  };
}
