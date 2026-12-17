// Orca pr-reviewers-request-actions.ts and use-gitlab-review-actions.ts.
// Use one confirmed change, bound to the viewed PR and provider account.
// Team keys follow T3 Code pullRequestReviewers.ts, MIT, Copyright (c) 2026 T3 Tools Inc.
import { reviewerCandidateKey, type ReviewerSource, type ReviewerPerson } from "@misty/ui";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { pullRequestScope } from "./pull_request_scope";

function validPerson(user: ReviewerPerson) {
  return (
    !!user &&
    Number.isSafeInteger(user.id) &&
    user.id > 0 &&
    typeof user.login === "string" &&
    !user.login.startsWith("-") &&
    /^[a-zA-Z0-9_.[\]-]{1,128}$/.test(user.login)
  );
}
const pageValid = (n: number) => Number.isInteger(n) && n >= 1 && n <= 100;
const team = (person: ReviewerPerson) => person.login.includes("/");
function validTeam(person: ReviewerPerson, owner: string) {
  if (
    !person ||
    !Number.isSafeInteger(person.id) ||
    person.id <= 0 ||
    typeof person.login !== "string"
  )
    return false;
  const parts = /^([A-Za-z0-9][A-Za-z0-9-]{0,38})\/[A-Za-z0-9_][A-Za-z0-9_.-]{0,99}$/.exec(
    person.login,
  );
  return !!parts && parts[1]!.toLowerCase() === owner;
}

const exact = (person: ReviewerPerson) => JSON.stringify([person.id, person.login]);
const snapshot = (viewer: ReviewerPerson | null, requested: ReviewerPerson[]) =>
  JSON.stringify([viewer && exact(viewer), requested.map(exact)]);

export function reviewerLookup(
  ...args: Parameters<typeof pullRequestScope>
): ReviewerSource | undefined {
  const [pr] = args;
  if (!["open", "opened"].includes(pr.state.toLowerCase())) return;
  const scope = pullRequestScope(...args);
  if (!scope) return;
  const { owner, gitlab, verify, current, onInvalidate, target } = scope;
  const repoOwner = target.remote.split("/")[3]!.toLowerCase();
  const reviewer = (person: ReviewerPerson) =>
    validPerson(person) || (!gitlab && validTeam(person, repoOwner));
  const pages = new Map<number, Set<string>>();
  let observed: string | undefined;
  let latestRead = 0;
  let teamsUnavailable = false;
  return {
    key: JSON.stringify([owner, target, pr.author]),
    provider: gitlab ? "GitLab" : "GitHub",
    project: target.remote.split("/").slice(3).join("/"),
    number: target.number,
    author: pr.author,
    revision: target.headSha,
    current,
    onInvalidate,
    async read(page) {
      verify();
      if (!pageValid(page)) throw Error("Invalid reviewer page.");
      // Do not accept the previous list while a later read is in flight,
      // after a failed refresh, or after a new reviewer picker takes over.
      const previous = observed;
      const request = ++latestRead;
      observed = undefined;
      if (page === 1 || !previous) {
        pages.clear();
        teamsUnavailable = false;
      }
      const result = await repositoryForgeAPI.reviewers(target, page);
      verify();
      if (
        request !== latestRead ||
        (result.viewer !== null && !validPerson(result.viewer)) ||
        (result.teamsAvailable !== undefined &&
          (gitlab || typeof result.teamsAvailable !== "boolean")) ||
        !Array.isArray(result.requested) ||
        !Array.isArray(result.candidates) ||
        result.candidates.length > (result.teamsAvailable ? 100 : 50) ||
        typeof result.hasMore !== "boolean" ||
        !result.requested.every(reviewer) ||
        !result.candidates.every(reviewer) ||
        new Set(result.requested.map(reviewerCandidateKey)).size !== result.requested.length ||
        new Set(result.requested.map((user) => user.login.toLowerCase())).size !==
          result.requested.length
      )
        throw Error("Reviewers unavailable.");
      const teams = result.candidates.filter(team).length;
      const key = snapshot(result.viewer, result.requested);
      if (
        teams > (result.teamsAvailable ? 50 : 0) ||
        result.candidates.length - teams > 50 ||
        (result.teamsAvailable === undefined && result.requested.some(team)) ||
        (page !== 1 && previous !== undefined && previous !== key)
      ) {
        pages.clear();
        throw Error("Reviewers unavailable.");
      }
      observed = key;
      teamsUnavailable ||= !result.teamsAvailable;
      pages.set(page, new Set(result.candidates.map(exact)));
      return result;
    },
    async change(change) {
      verify();
      const { page, viewer, expected, person, action } = change;
      if (
        !pageValid(page) ||
        !reviewer(person) ||
        !validPerson(viewer) ||
        !Array.isArray(expected) ||
        !expected.every(reviewer) ||
        snapshot(viewer, expected) !== observed ||
        !pages.has(page) ||
        !(action === "remove"
          ? page === 1 &&
            expected.some((user) => user.id === person.id && user.login === person.login)
          : action === "request" &&
            pages.get(page)?.has(exact(person)) &&
            (!team(person) || !teamsUnavailable) &&
            person.login.toLowerCase() !== pr.author.toLowerCase() &&
            !expected.some(
              (user) =>
                reviewerCandidateKey(user) === reviewerCandidateKey(person) ||
                user.login.toLowerCase() === person.login.toLowerCase(),
            ))
      )
        throw Error("Refresh the reviewer list.");
      pages.clear();
      observed = undefined;
      await repositoryForgeAPI.changeReviewer(target, change);
      verify();
    },
  };
}
