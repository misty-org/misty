import { rank, type Uses } from "./search_rank";
import type { FoundHit, SearchKind } from "./search_types";

const weights: Record<string, number> = {
  "Needs you": 3.2,
  Actions: 3,
  Open: 1.5,
  "Pinned commands": 1.4,
  "Go to": 1.3,
  "Open tabs": 1.25,
  "Browser tabs": 1.2,
  "Build threads": 1.2,
  Bots: 1.2,
  Automations: 1.15,
  Projects: 1.1,
  Spaces: 1.1,
  Chats: 1.2,
  Agents: 1.1,
  Space: 1,
  Files: 0.9,
  "On this computer": 0.85,
  Artifacts: 0.95,
  Settings: 0.9,
  Commands: 0.9,
  Notebooks: 1,
  Messages: 0.8,
  Apps: 0.7,
};

/** What was found, the best first and each thing once. */
export function rankHits<Hit extends FoundHit>(
  found: readonly Hit[],
  kind: SearchKind,
  words: string,
  uses: Uses = {},
  here?: SearchKind,
  now = Date.now(),
) {
  const best = new Map<string, Hit>();
  for (const hit of found) {
    const known = best.get(hit.id);
    if (
      !known ||
      hit.match > known.match ||
      (hit.excerpt && !known.excerpt && hit.match === known.match)
    )
      best.set(hit.id, hit);
  }
  const fits = (hit: Hit) => kind === "all" || hit.kind === kind || hit.also?.includes(kind);
  const shown = [...best.values()].filter(fits);
  const score = (hit: Hit) => {
    const use = uses[hit.id];
    if (!words) {
      const recency =
        Math.max(Date.parse(hit.updatedAt ?? "") || 0, use?.last ?? 0) + (use?.count ?? 0);
      if (hit.group === "Pinned commands") return 1e15 + recency + (hit.match || 0);
      return recency;
    }
    return rank({
      match: hit.match,
      weight: (weights[hit.group] ?? 1) * (here && hit.kind === here ? 1.3 : 1),
      updatedAt: hit.updatedAt,
      use,
      query: words,
      now,
    });
  };
  const ranked = shown
    .map((hit) => ({ hit, score: score(hit) }))
    .sort((a, b) => b.score - a.score)
    .map(({ hit }) => hit);
  return { ranked, fits };
}

/** Ranked hits under their headings, the best one on its own when everything was searched. */
export function grouped<Hit extends FoundHit>(
  hits: readonly Hit[],
  kind: SearchKind,
  typed: boolean,
) {
  const groups = new Map<string, Hit[]>();
  const cap = kind === "all" ? (typed ? 4 : 5) : 40;
  for (const [index, hit] of hits.entries()) {
    if (!typed && kind === "all" && hit.group === "Actions") continue;
    const heading =
      typed && index === 0 && kind === "all"
        ? "Top hit"
        : !typed &&
            hit.group !== "Actions" &&
            hit.group !== "Pinned commands" &&
            kind !== "commands" &&
            hit.kind !== "workspaces"
          ? "Recents"
          : hit.group;
    const list = groups.get(heading) ?? [];
    if (!typed && kind === "all" && hit.group === "Open tabs") {
      if (list.length < 9) list.push({ ...hit, shortcutId: "workspace.tab_" + (list.length + 1) });
    } else if (list.length < (heading === "Actions" ? 6 : cap)) list.push(hit);
    groups.set(heading, list);
  }
  return [...groups];
}
