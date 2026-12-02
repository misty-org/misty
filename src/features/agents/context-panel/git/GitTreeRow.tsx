// Adapted from desktop-cc-gui (MIT, Copyright (c) 2026 zhukunpenglinyutong).
import { ChevronDown, ChevronRight, Folder, FolderOpen, Minus, Plus, Undo2 } from "lucide-react";
import { memo, useMemo, type CSSProperties, type ReactNode } from "react";
import {
  ActionBar,
  Checkbox,
  cn,
  iconBarItem,
  Pressable,
  RowTools,
  rowShape,
  Surface,
  Text,
  Tooltip,
  type TextTone,
} from "@misty/ui";
import { getFileTreeIconSvg } from "@/features/agents/context-panel/files/file_icons";
import type { GitTreeDirNode } from "./git_tree";
import type { GitFileEntry } from "./git_api";
import { remCss } from "@misty/ui";

const LETTERS: Record<GitFileEntry["status"], string> = {
  modified: "M",
  added: "A",
  deleted: "D",
  renamed: "R",
  typechange: "T",
};

function statusTone(status: string): TextTone {
  if (status === "added" || status === "untracked") return "added";
  if (status === "deleted") return "removed";
  return "changed";
}

const glyphCell = "grid size-4 flex-none place-items-center";

const rowClass = cn(rowShape, "group/row relative text-meta");

type SelectedState = "all" | "some" | "none";

const checkedOf = (state: SelectedState) =>
  state === "all" ? true : state === "some" ? "indeterminate" : false;

interface FileRowProps {
  entry: GitFileEntry;
  style?: CSSProperties;
  indent?: number;
  isSelected?: boolean;
  onToggleSelect?: (path: string) => void;
  actionLabel: string;
  actionKind: "stage" | "unstage";
  isNew?: boolean;
  discardLabel?: string;
  onDiscard?: (path: string) => void;
  onAction: (path: string) => void;
  onOpen: (path: string) => void;
  menu?: (entry: GitFileEntry, row: ReactNode) => ReactNode;
  actionBusy: boolean;
  displayName?: string;
}

const nameButtonClass = "flex min-w-0 flex-1 items-baseline overflow-hidden text-left text-meta";

function FileNameCell(props: {
  path: string;
  displayName?: string;
  status: string;
  isNew: boolean;
  onOpen: (path: string) => void;
}) {
  const slash = Math.max(props.path.lastIndexOf("/"), props.path.lastIndexOf("\\"));
  const folder = slash > 0 ? props.path.slice(0, slash + 1) : "";
  const name = slash >= 0 ? props.path.slice(slash + 1) : props.path;
  const icon = useMemo(
    () => getFileTreeIconSvg(props.displayName ?? name, false),
    [props.displayName, name],
  );
  return (
    <>
      <span
        className={cn("git-row-icon", glyphCell)}
        aria-hidden="true"
        dangerouslySetInnerHTML={{ __html: icon }}
      />
      <Tooltip content={props.path}>
        <Pressable
          className={nameButtonClass}
          aria-label={props.isNew ? `${props.path} (new)` : props.path}
          onClick={() => props.onOpen(props.path)}
        >
          {folder && !props.displayName ? (
            <Text tone="muted" dir="rtl" className="text-left">
              <bdo dir="ltr">{folder}</bdo>
            </Text>
          ) : null}
          <Text
            tone={statusTone(props.status)}
            weight="medium"
            className={cn(props.status === "deleted" && "line-through opacity-80")}
            data-git-status={props.status}
          >
            {props.displayName ?? name}
          </Text>
        </Pressable>
      </Tooltip>
    </>
  );
}

function FileStats({ entry }: { entry: GitFileEntry }) {
  return (
    <span className="flex flex-none items-center gap-1 text-micro tabular-nums">
      {entry.additions !== undefined ? (
        <Text bare tone="added">
          +{entry.additions}
        </Text>
      ) : null}
      {entry.deletions !== undefined && entry.deletions > 0 ? (
        <Text bare tone="removed">
          −{entry.deletions}
        </Text>
      ) : null}
    </span>
  );
}

function RowActions(props: {
  paths: string[];
  actionLabel?: string;
  actionKind?: "stage" | "unstage";
  actionBusy: boolean;
  discardLabel?: string;
  onDiscard?: () => void;
  onAction?: () => void;
}) {
  return (
    <RowTools reveal="cover">
      <ActionBar
        label="File actions"
        size="sm"
        width="content"
        items={[
          ...(props.discardLabel !== undefined && props.onDiscard
            ? [
                iconBarItem({
                  id: "discard",
                  icon: Undo2,
                  label: props.discardLabel,
                  size: "sm",
                  priority: 1,
                  disabled: props.actionBusy,
                  onSelect: props.onDiscard,
                }),
              ]
            : []),
          ...(props.actionLabel !== undefined && props.onAction
            ? [
                iconBarItem({
                  id: "action",
                  icon: props.actionKind === "stage" ? Plus : Minus,
                  label: props.actionLabel,
                  size: "sm",
                  priority: 2,
                  disabled: props.actionBusy,
                  onSelect: props.onAction,
                }),
              ]
            : []),
        ]}
      />
    </RowTools>
  );
}

export const FileRow = memo(function FileRow({
  entry,
  style,
  indent,
  isSelected,
  onToggleSelect,
  actionLabel,
  actionKind,
  isNew = false,
  discardLabel,
  onDiscard,
  onAction,
  onOpen,
  menu,
  actionBusy,
  displayName,
}: FileRowProps) {
  const status = isNew ? "untracked" : entry.status;
  const row = (
    <Surface
      as="li"
      tone="none"
      wash="row"
      style={{ ...style, paddingLeft: remCss(indent ?? 12) }}
      className={rowClass}
      data-git-row={entry.path}
    >
      {onToggleSelect ? (
        <Checkbox
          checked={Boolean(isSelected)}
          onCheckedChange={() => onToggleSelect(entry.path)}
          aria-label={entry.path}
        />
      ) : null}
      <Text
        bare
        tone={statusTone(status)}
        weight="semibold"
        className="w-3.5 flex-none text-center text-micro"
        data-git-status={status}
        aria-hidden="true"
      >
        {isNew ? "?" : LETTERS[entry.status]}
      </Text>
      <FileNameCell
        path={entry.path}
        displayName={displayName}
        status={status}
        isNew={isNew}
        onOpen={onOpen}
      />
      <FileStats entry={entry} />
      <RowActions
        paths={[entry.path]}
        actionLabel={actionLabel}
        actionKind={actionKind}
        actionBusy={actionBusy}
        discardLabel={discardLabel}
        onDiscard={onDiscard ? () => onDiscard(entry.path) : undefined}
        onAction={() => onAction(entry.path)}
      />
    </Surface>
  );
  return <>{menu ? menu(entry, row) : row}</>;
});

interface DirectoryRowProps {
  node: GitTreeDirNode;
  style?: CSSProperties;
  indent?: number;
  isOpen: boolean;
  onToggleOpen: (id: string) => void;
  selectedState: SelectedState;
  onToggleSelect: (paths: string[]) => void;
  actionLabel?: string;
  actionKind?: "stage" | "unstage";
  onAction?: (paths: string[]) => void;
  discardLabel?: string;
  onDiscard?: (paths: string[]) => void;
  actionBusy: boolean;
}

export const DirectoryRow = memo(function DirectoryRow({
  node,
  style,
  indent,
  isOpen,
  onToggleOpen,
  selectedState,
  onToggleSelect,
  actionLabel,
  actionKind,
  onAction,
  discardLabel,
  onDiscard,
  actionBusy,
}: DirectoryRowProps) {
  const Chevron = isOpen ? ChevronDown : ChevronRight;
  const FolderIcon = isOpen ? FolderOpen : Folder;
  return (
    <Surface
      as="li"
      tone="none"
      wash="row"
      style={{ ...style, paddingLeft: remCss(indent ?? 12) }}
      className={rowClass}
    >
      <Pressable
        className={glyphCell}
        aria-expanded={isOpen}
        aria-label={`${isOpen ? "Collapse" : "Expand"} folder ${node.name}`}
        onClick={() => onToggleOpen(node.id)}
      >
        <Text bare tone="muted" className="flex">
          <Chevron size={14} aria-hidden="true" />
        </Text>
      </Pressable>
      <Checkbox
        checked={checkedOf(selectedState)}
        onCheckedChange={() => onToggleSelect(node.allPaths)}
        aria-label={node.path}
      />
      <Text
        bare
        tone="working"
        className={cn("git-row-icon", glyphCell)}
        data-folder
        aria-hidden="true"
      >
        <FolderIcon size={15} />
      </Text>
      <Tooltip content={node.path}>
        <Pressable className={nameButtonClass} onClick={() => onToggleOpen(node.id)}>
          <Text tone="default" weight="medium">
            {node.name}
          </Text>
          <Text bare tone="muted" className="ml-1.5 flex-none">
            ({node.allPaths.length})
          </Text>
        </Pressable>
      </Tooltip>
      <RowActions
        paths={node.allPaths}
        actionLabel={actionLabel}
        actionKind={actionKind}
        actionBusy={actionBusy}
        discardLabel={discardLabel}
        onDiscard={onDiscard ? () => onDiscard(node.allPaths) : undefined}
        onAction={onAction ? () => onAction(node.allPaths) : undefined}
      />
    </Surface>
  );
});
