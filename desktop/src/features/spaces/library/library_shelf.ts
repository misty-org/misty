import { useMemo } from "react";
import { useUserStore } from "@/features/account/core";
import {
  artifactDisplayTitle,
  artifactTypeLabel,
  artifactVisualKind,
} from "@/features/spaces/artifacts/artifact_kinds";
import type { Artifact } from "@/features/spaces/artifacts/artifact_types";
import { useSpaceArtifacts } from "@/features/spaces/artifacts/use_space_artifacts";

/** Everyone in the Space can open it. */
export const isShared = (item: Pick<Artifact, "open">) => item.open === true;

export const titleOf = (item: Pick<Artifact, "name">) => artifactDisplayTitle(item.name);

export const kindOf = (item: Artifact) => (item.notebook ? "notebook" : artifactVisualKind(item));

export const kindName = (item: Artifact) => (item.notebook ? "Notebook" : artifactTypeLabel(item));

export const placeOf = (item: Pick<Artifact, "position" | "created_at">) =>
  item.position ?? Date.parse(item.created_at) / 1000;

const inOrder = (a: Artifact, b: Artifact) => placeOf(a) - placeOf(b) || a.id.localeCompare(b.id);

/** What one person sees of a Space's Library: only what is shared, and their own. */
export interface Shelf {
  me: string;
  items: Artifact[];
  /** Notebooks and loose pages, in the order they were put in. */
  top: Artifact[];
  find(id: string | null | undefined): Artifact | undefined;
  /** The notebook it shows under. A page in a notebook this person can't open is loose for them. */
  bookOf(item: Artifact): Artifact | undefined;
  pagesIn(id: string): Artifact[];
}

export function shelfOf(items: Artifact[], me: string): Shelf {
  const byId = new Map(items.map((item) => [item.id, item]));
  const unique = [...byId.values()];
  const bookOf = (item: Artifact) => {
    const book = item.notebook_id && item.notebook_id !== item.id ? byId.get(item.notebook_id) : undefined;
    return book?.notebook ? book : undefined;
  };
  const inside = new Map<string, Artifact[]>();
  const top: Artifact[] = [];
  for (const item of unique) {
    const book = bookOf(item);
    if (!book) top.push(item);
    else inside.set(book.id, [...(inside.get(book.id) ?? []), item]);
  }
  top.sort(inOrder);
  for (const pages of inside.values()) pages.sort(inOrder);
  return {
    me,
    items: unique,
    top,
    find: (id) => (id ? byId.get(id) : undefined),
    bookOf,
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
