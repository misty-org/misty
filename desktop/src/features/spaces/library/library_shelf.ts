import { useMemo } from "react";
import { useUserStore } from "@/features/account/core";
import {
  artifactDisplayTitle,
  artifactTypeLabel,
  artifactVisualKind,
} from "@/features/spaces/artifacts/artifact_kinds";
import { docTypeMeta } from "@/features/spaces/artifacts/doc_types";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { useSpaceArtifacts } from "@/features/spaces/artifacts/use_space_artifacts";

/** Everyone in the Space can open it. */
export const isShared = (item: Pick<Artifact, "open">) => item.open === true;

export const titleOf = (item: Pick<Artifact, "name">) => artifactDisplayTitle(item.name);

export const kindOf = (item: Artifact) => (item.notebook ? "notebook" : artifactVisualKind(item));

export const kindName = (item: Artifact) => {
  const typed = docTypeMeta(item.doc_type);
  if (typed) return typed.shortLabel;
  return item.notebook ? "Notebook" : artifactTypeLabel(item);
};

export const placeOf = (item: Pick<Artifact, "position" | "created_at">) =>
  item.position ?? Date.parse(item.created_at) / 1000;

const inOrder = (a: Artifact, b: Artifact) => placeOf(a) - placeOf(b) || a.id.localeCompare(b.id);

/** What one person sees of a Space's Library: only what is shared, and their own. */
export interface Shelf {
  me: string;
  items: Artifact[];
  /** Notebooks and loose root documents, in the order they were put in. */
  top: Artifact[];
  find(id: string | null | undefined): Artifact | undefined;
  /** The notebook it shows under (legacy one-level helper). */
  bookOf(item: Artifact): Artifact | undefined;
  /** The immediate parent document or notebook, if visible. */
  parentOf(item: Artifact): Artifact | undefined;
  /** Ordered ancestor chain from root down to immediate parent. */
  ancestorsOf(item: Artifact): Artifact[];
  /** Immediate children nested under `id` (via `parent_artifact_id` or `notebook_id`). */
  childrenOf(id: string): Artifact[];
  /** True when `candidateId` is inside `ancestorId`'s subtree (cycle guard). */
  isDescendant(candidateId: string, ancestorId: string): boolean;
  pagesIn(id: string): Artifact[];
}

export function shelfOf(items: Artifact[], me: string): Shelf {
  const byId = new Map(items.map((item) => [item.id, item]));
  const unique = [...byId.values()];
  const parentOf = (item: Artifact): Artifact | undefined => {
    const pid = item.parent_artifact_id || item.notebook_id;
    if (!pid || pid === item.id) return undefined;
    const parent = byId.get(pid);
    if (!parent) return undefined;
    // If linked only via notebook_id, require parent.notebook; parent_artifact_id works for any doc.
    if (!item.parent_artifact_id && !parent.notebook) return undefined;
    return parent;
  };
  const bookOf = (item: Artifact) => {
    const book =
      item.notebook_id && item.notebook_id !== item.id ? byId.get(item.notebook_id) : undefined;
    return book?.notebook ? book : parentOf(item);
  };
  const inside = new Map<string, Artifact[]>();
  const top: Artifact[] = [];
  for (const item of unique) {
    const parent = parentOf(item);
    if (!parent) top.push(item);
    else inside.set(parent.id, [...(inside.get(parent.id) ?? []), item]);
  }
  top.sort(inOrder);
  for (const pages of inside.values()) pages.sort(inOrder);

  const ancestorsOf = (item: Artifact): Artifact[] => {
    const chain: Artifact[] = [];
    const seen = new Set<string>([item.id]);
    let cur = parentOf(item);
    while (cur && !seen.has(cur.id) && chain.length < 32) {
      seen.add(cur.id);
      chain.unshift(cur);
      cur = parentOf(cur);
    }
    return chain;
  };

  const isDescendant = (candidateId: string, ancestorId: string): boolean => {
    if (candidateId === ancestorId) return true;
    const target = byId.get(candidateId);
    if (!target) return false;
    return ancestorsOf(target).some((anc) => anc.id === ancestorId);
  };

  return {
    me,
    items: unique,
    top,
    find: (id) => (id ? byId.get(id) : undefined),
    bookOf,
    parentOf,
    ancestorsOf,
    childrenOf: (id) => inside.get(id) ?? [],
    isDescendant,
    pagesIn: (id) => inside.get(id) ?? [],
  };
}

export function useShelf(spaceId: string) {
  const { artifacts, loaded, error, retry } = useSpaceArtifacts(spaceId);
  const me = useUserStore((state) => state.me?.id ?? "");
  const shelf = useMemo(() => shelfOf(artifacts, me), [artifacts, me]);
  return { shelf, loaded, error, retry };
}

/** Where a page goes to land right before another one of the same list. */
export function placeBefore(list: Artifact[], target: Artifact, moved: string): number {
  const rest = list.filter((item) => item.id !== moved);
  const at = rest.findIndex((item) => item.id === target.id);
  const next = placeOf(target);
  const previous = rest[at - 1];
  return previous ? (placeOf(previous) + next) / 2 : next - 1;
}
