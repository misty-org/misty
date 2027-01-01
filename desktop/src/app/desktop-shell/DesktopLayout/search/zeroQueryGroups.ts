import type { SearchHit } from "./searchTypes";

export function buildZeroQueryGroups(params: {
  enabled: boolean;
  words: string;
  kind: string;
  needsYouHits: SearchHit[];
  local: SearchHit[];
  hits: SearchHit[];
  newThreadInHit: SearchHit | null;
  switchSpaceHit: SearchHit | null;
}): [string, SearchHit[]][] {
  const { enabled, words, kind, needsYouHits, local, hits, newThreadInHit, switchSpaceHit } =
    params;
  if (!enabled || words || kind !== "all") return [];
  const groups: [string, SearchHit[]][] = [];

  if (needsYouHits.length) {
    groups.push(["Needs you", needsYouHits.slice(0, 3)]);
  }

  const pinned = local.filter((hit) => hit.group === "Pinned commands");
  const quick: SearchHit[] = [
    ...pinned,
    ...(newThreadInHit ? [newThreadInHit] : []),
    ...(switchSpaceHit ? [switchSpaceHit] : []),
  ].slice(0, 4);
  if (quick.length) {
    groups.push(["Quick actions", quick]);
  }

  const recents = hits
    .filter(
      (hit) =>
        hit.group === "Build threads" ||
        hit.group === "Bots" ||
        hit.group === "Browser tabs" ||
        hit.group === "Space",
    )
    .slice(0, 5);
  if (recents.length) {
    groups.push(["Recent", recents]);
  }

  const goTo = local.filter((hit) => hit.group === "Go to");
  if (goTo.length) {
    groups.push(["Go to", goTo]);
  }

  return groups;
}
