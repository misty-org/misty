import type { MemoryFileRecord, MemoryTreeNode } from "./memory_file_types";

export interface MemorySpaceSummary {
  id: string;
  name: string;
}

/**
 * Returns true when a memory file originated outside the owner (agent, website, or teammate)
 * and the owner has not yet checked its current version ("I checked this").
 */
export function needsOriginCheck(file: MemoryFileRecord): boolean {
  if (file.origin === "you") return false;
  return file.checked_version < file.version;
}

function compareNodes(a: MemoryTreeNode, b: MemoryTreeNode): number {
  const rank = (kind: MemoryTreeNode["kind"]) => {
    switch (kind) {
      case "owner_root":
        return 0;
      case "teammates_root":
        return 1;
      case "teammate":
        return 2;
      case "folder":
        return 3;
      case "file":
        return 4;
      default:
        return 5;
    }
  };
  const diff = rank(a.kind) - rank(b.kind);
  if (diff !== 0) return diff;
  return a.name.localeCompare(b.name, undefined, { sensitivity: "base" });
}

function sortTree(node: MemoryTreeNode): void {
  node.children.sort(compareNodes);
  for (const child of node.children) {
    if (child.children.length > 0) sortTree(child);
  }
}

function insertFileUnder(
  root: MemoryTreeNode,
  file: MemoryFileRecord,
  options: { readOnly: boolean; prefixId: string },
): void {
  const segments = file.path
    .split("/")
    .map((part) => part.trim())
    .filter(Boolean);
  if (segments.length === 0) return;

  let parent = root;
  const folderSegments = segments.slice(0, -1);
  let currentPath = "";

  for (const segment of folderSegments) {
    currentPath = currentPath ? `${currentPath}/${segment}` : segment;
    const folderId = `${options.prefixId}:folder:${currentPath}`;
    let folder = parent.children.find((child) => child.kind === "folder" && child.id === folderId);
    if (!folder) {
      folder = {
        id: folderId,
        name: segment,
        path: currentPath,
        kind: "folder",
        read_only: options.readOnly,
        children: [],
      };
      parent.children.push(folder);
    }
    parent = folder;
  }

  const fileName = segments[segments.length - 1]!;
  parent.children.push({
    id: `file:${file.id}`,
    name: fileName,
    path: file.path,
    kind: "file",
    is_public: file.is_public,
    read_only: options.readOnly,
    origin: file.origin,
    needs_check: needsOriginCheck(file),
    file,
    children: [],
  });
}

/**
 * Builds the zoomable Memory tree:
 * `[Space] -> You / Teammates -> folders -> files`
 * Trashed files are excluded from the active tree. Departed files (30-day move window)
 * appear under a dedicated `"departed"` Space group when present.
 */
export function buildMemoryTree(
  spaces: readonly MemorySpaceSummary[],
  files: readonly MemoryFileRecord[],
  currentUserId: string,
): MemoryTreeNode[] {
  const activeFiles = files.filter((file) => file.trashed_at === null);
  const spaceNodes: MemoryTreeNode[] = [];

  for (const space of spaces) {
    const ownerRoot: MemoryTreeNode = {
      id: `space:${space.id}:you`,
      name: "You",
      path: `${space.id}/you`,
      kind: "owner_root",
      read_only: false,
      children: [],
    };
    const teammatesRoot: MemoryTreeNode = {
      id: `space:${space.id}:teammates`,
      name: "Teammates",
      path: `${space.id}/teammates`,
      kind: "teammates_root",
      read_only: true,
      children: [],
    };
    const teammateNodes = new Map<string, MemoryTreeNode>();

    for (const file of activeFiles) {
      if (file.departed_at !== null || file.space_id !== space.id) continue;

      if (file.owner_user_id === currentUserId) {
        insertFileUnder(ownerRoot, file, {
          readOnly: false,
          prefixId: `space:${space.id}:you`,
        });
      } else if (file.is_public) {
        let teammate = teammateNodes.get(file.owner_user_id);
        if (!teammate) {
          teammate = {
            id: `space:${space.id}:teammate:${file.owner_user_id}`,
            name: file.owner_display_name?.trim() || file.owner_user_id,
            path: `${space.id}/teammates/${file.owner_user_id}`,
            kind: "teammate",
            read_only: true,
            children: [],
          };
          teammateNodes.set(file.owner_user_id, teammate);
          teammatesRoot.children.push(teammate);
        }
        insertFileUnder(teammate, file, {
          readOnly: true,
          prefixId: teammate.id,
        });
      }
    }

    const spaceNode: MemoryTreeNode = {
      id: `space:${space.id}`,
      name: space.name,
      path: space.id,
      kind: "space",
      children: [ownerRoot, teammatesRoot],
    };
    sortTree(spaceNode);
    spaceNodes.push(spaceNode);
  }

  const departedFiles = activeFiles.filter(
    (file) =>
      file.owner_user_id === currentUserId && (file.departed_at !== null || file.space_id === null),
  );
  if (departedFiles.length > 0) {
    const departedOwnerRoot: MemoryTreeNode = {
      id: "space:departed:you",
      name: "You",
      path: "departed/you",
      kind: "owner_root",
      read_only: false,
      children: [],
    };
    for (const file of departedFiles) {
      insertFileUnder(departedOwnerRoot, file, {
        readOnly: false,
        prefixId: "space:departed:you",
      });
    }
    const departedSpace: MemoryTreeNode = {
      id: "space:departed",
      name: "Moved or left Spaces",
      path: "departed",
      kind: "space",
      children: [departedOwnerRoot],
    };
    sortTree(departedSpace);
    spaceNodes.push(departedSpace);
  }

  return spaceNodes;
}

/**
 * Finds the full path of tree nodes from root down to the leaf node matching `fileId`
 * for instant search-jump navigation. Returns null if not present.
 */
export function findNodePathByFileId(
  root: MemoryTreeNode | readonly MemoryTreeNode[],
  fileId: string,
): MemoryTreeNode[] | null {
  const roots = Array.isArray(root)
    ? (root as readonly MemoryTreeNode[])
    : [root as MemoryTreeNode];

  const search = (node: MemoryTreeNode, trail: MemoryTreeNode[]): MemoryTreeNode[] | null => {
    const nextTrail = [...trail, node];
    if (node.kind === "file" && node.file?.id === fileId) {
      return nextTrail;
    }
    for (const child of node.children) {
      const found = search(child, nextTrail);
      if (found) return found;
    }
    return null;
  };

  for (const candidate of roots) {
    const found = search(candidate, []);
    if (found) return found;
  }
  return null;
}
