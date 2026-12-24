import { ActionSheet } from "@misty/ui-native";
import { ArchiveRestore, ChartPie, CopyCheck, Diff, FileArchive, FolderTree, History, Merge, PenLine } from "lucide-react-native";
import { isComputer } from "./computer_source";
import { titleFor } from "./file_words";
import type { OpenPlace, PhoneFile } from "./source";
import { canZip, opensArchive } from "./tools/archives";

export type ToolAct = "renameMany" | "extract" | "zip" | "compare" | "compareWith" | "sizes" | "duplicates" | "arrange" | "mergeInto" | "versions";

/** What else Files can do with these. */
export function toolsFor({ place, source }: OpenPlace, files: readonly PhoneFile[]): ReadonlySet<ToolAct> {
  const tools = new Set<ToolAct>();
  // Photos keeps its pictures itself, and only lets them be seen, added and deleted.
  if (place.kind === "photos") return tools;
  const [first, second, third] = files;
  if (!first) return tools;
  const own = files.every((file) => !file.readOnly);
  const canPut = own && Boolean(source.put && source.createFolder);
  // A place itself has no folder over it to keep a zip in.
  const isPlace = first.path === place.root || (isComputer(source) && first.path === source.started()?.home);
  if (canZip(source) && own && !isPlace) tools.add("zip");
  if (second) {
    if (own && source.rename) tools.add("renameMany");
    if (!third && first.folder === second.folder) tools.add("compare");
    return tools;
  }
  if (own) tools.add("compareWith");
  if (!first.folder) {
    if (opensArchive(source, first)) tools.add("extract");
    if (place.kind === "computer") tools.add("versions");
    return tools;
  }
  tools.add("sizes").add("duplicates");
  if (canPut) tools.add("arrange");
  if (canPut && !isPlace) tools.add("mergeInto");
  return tools;
}

const rows: { tool: ToolAct; label: string; icon: typeof Diff }[] = [
  { tool: "renameMany", label: "Rename all of them", icon: PenLine },
  { tool: "extract", label: "Extract", icon: ArchiveRestore },
  { tool: "zip", label: "Make a zip", icon: FileArchive },
  { tool: "compare", label: "Compare these two", icon: Diff },
  { tool: "compareWith", label: "Compare with", icon: Diff },
  { tool: "versions", label: "Versions", icon: History },
  { tool: "sizes", label: "Folder sizes", icon: ChartPie },
  { tool: "duplicates", label: "Find duplicates", icon: CopyCheck },
  { tool: "arrange", label: "Sort into folders", icon: FolderTree },
  { tool: "mergeInto", label: "Merge into another folder", icon: Merge },
];

export function ToolSheet({ open, onClose, at, files, onAct }: { open: boolean; onClose: () => void; at: OpenPlace; files: readonly PhoneFile[]; onAct: (tool: ToolAct) => void }) {
  const can = toolsFor(at, files);
  return <ActionSheet open={open} onClose={onClose} label={`Tools for ${titleFor(files)}`} rows={rows.filter(({ tool }) => can.has(tool)).map(({ tool, label, icon }) => ({ label, icon, onPress: () => onAct(tool) }))} />;
}
