// Adapted from Orca worktree-lineage-projection.ts, child-workspaces-toggle-target.ts
// and sleeping-workspaces-visibility.ts. MIT © 2026 Lovecast Inc.
import type { LocalWorkspaceEntry, WorkspaceCatalog } from "./catalog";

const maxDepth = 32;

export function projectWorkspaceTree(catalog: WorkspaceCatalog, active?: string) {
  const rows = catalog.items.filter((item) => !item.archived);
  const byId = new Map(rows.map((item) => [item.id, item]));
  const children = new Map<string, LocalWorkspaceEntry[]>();
  const ancestors = new Map<string, string[]>();
  const heights = new Map<string, number>();
  const broken = new Set<string>();
  // Ignore broken chains as a unit. A stale parent or a corrupt device
  // preference must never make an entire workspace group unreachable.
  for (const item of rows) {
    let node: LocalWorkspaceEntry | undefined = item;
    const chain: string[] = [];
    while (node?.parentId) {
      node = byId.get(node.parentId);
      if (!node || chain.length >= maxDepth || node.id === item.id || chain.includes(node.id)) {
        broken.add(item.id);
        chain.length = 0;
        break;
      }
      chain.push(node.id);
    }
    ancestors.set(item.id, chain);
    chain.forEach((key, index) => heights.set(key, Math.max(index + 1, heights.get(key) ?? 0)));
    const parent = chain[0];
    if (parent) {
      const siblings = children.get(parent) ?? [];
      siblings.push(item);
      children.set(parent, siblings);
    }
  }
  const lineage = (id: string) => ancestors.get(id) ?? [];
  function canParent(id: string, parent: string) {
    if (!byId.has(id) || !byId.has(parent) || parent === id || lineage(parent).includes(id))
      return false;
    const depth = lineage(parent).length + 1;
    return !broken.has(parent) && depth + (heights.get(id) ?? 0) <= maxDepth;
  }
  const ordered: LocalWorkspaceEntry[] = [];
  const append = (item: LocalWorkspaceEntry) => {
    const hidden =
      (item.sleeping && !catalog.showSleeping) ||
      lineage(item.id).some((id) => byId.get(id)?.folded);
    if (item.id === active || !hidden) ordered.push(item);
    for (const child of children.get(item.id) ?? []) append(child);
  };
  for (const item of rows) if (!lineage(item.id).length) append(item);
  function toggleTarget(id?: string) {
    return id && [id, ...lineage(id)].find((key) => children.has(key));
  }
  return { ordered, byId, children, lineage, canParent, toggleTarget };
}

export type WorkspaceTree = ReturnType<typeof projectWorkspaceTree>;
