import type { MemoryTreeNode as UiMemoryTreeNode } from "@misty/ui";
import type {
  MemoryFileRecord,
  MemoryTreeNode as WorkMemoryTreeNode,
} from "@misty/work/memory/memory_file_types";
import { needsOriginCheck } from "@misty/work/memory/memory_tree";

export {
  extractFileIdFromNodeId,
  extractFolderPrefix,
  formatMemoryProvenance,
  formatMoveDeadline,
} from "@misty/work/memory/memory_words";

function mapKind(kind: WorkMemoryTreeNode["kind"]): UiMemoryTreeNode["kind"] {
  if (kind === "space") return "space";
  if (kind === "owner_root" || kind === "teammates_root") return "branch";
  if (kind === "file") return "file";
  return "folder";
}

function mapProvenance(file: MemoryFileRecord | undefined): UiMemoryTreeNode["provenance"] {
  if (!file) return undefined;
  if (file.origin === "website" || file.origin === "agent") return "outside";
  if (file.origin === "teammate") return "teammate";
  return "owner";
}

export function toUiMemoryTreeNode(node: WorkMemoryTreeNode): UiMemoryTreeNode {
  const file = node.file;
  const needsCheck = file ? needsOriginCheck(file) : Boolean(node.needs_check);
  const provenanceLabel =
    file && needsCheck ? (file.origin === "website" ? "From website" : "Needs check") : undefined;
  return {
    id: node.id,
    name: node.name,
    kind: mapKind(node.kind),
    visibility: node.kind === "file" ? (node.is_public ? "public" : "private") : undefined,
    readOnly: node.read_only,
    provenance: mapProvenance(file),
    needsCheck,
    provenanceLabel,
    ownerName: file?.owner_display_name,
    detail: file ? `v${file.version}` : undefined,
    children: node.children.map(toUiMemoryTreeNode),
  };
}
