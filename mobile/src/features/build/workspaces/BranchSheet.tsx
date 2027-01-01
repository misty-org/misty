import {
  branchChange,
  branchIndex,
  branchRows,
  branchRowText,
  createBranchOptions,
  type GitBranchCatalog,
} from "@misty-ui/shared/review";
import { allowedWorkspaceRef } from "@misty/core/workspaces/worktreeNames";
import {
  BottomSheet,
  Icon,
  Notice,
  OptionRow,
  PaneLoading,
  SearchField,
  Text,
} from "@misty-ui/mobile";
import { GitBranch, GitBranchPlus } from "lucide-react-native";
import { useMemo, useState } from "react";
import { View } from "react-native";
import { askWorkspace, useAsked, useDoing } from "@/state/asked";
import { readTree } from "@/state/workspaceStore";
import { useWorkspace } from "@/features/build/repository/AskedPage";

type Row = {
  key: string;
  label: string;
  line?: string;
  made?: boolean;
  selected?: boolean;
  disabled?: boolean;
  onPress: () => void;
};
/** A repository can have thousands. The search looks through all of them. */
const MOST_SHOWN = 100;

function Branches({
  open,
  onClose,
  title,
  workspaceId,
  problem,
  rowsOf,
}: {
  open: boolean;
  onClose: () => void;
  title: string;
  workspaceId: string;
  problem?: string;
  rowsOf: (catalog: GitBranchCatalog, query: string) => Row[];
}) {
  const { computer } = useWorkspace(workspaceId);
  const {
    answer,
    problem: unread,
    reload,
  } = useAsked(open ? computer?.id : undefined, "git.branches", { workspace: workspaceId });
  const [query, setQuery] = useState("");
  const [wasOpen, setWasOpen] = useState(open);
  if (open !== wasOpen) {
    setWasOpen(open);
    if (open) setQuery("");
  }
  const rows = answer ? rowsOf(answer, query) : [];
  return (
    <BottomSheet full open={open} onClose={onClose} title={title}>
      <View className="gap-2 px-3 pb-2">
        <SearchField label="Search branches" value={query} onChangeText={setQuery} />
        {problem ? <Notice tone="error" message={problem} /> : null}
      </View>
      {answer ? (
        <>
          {rows.slice(0, MOST_SHOWN).map(({ key, made, ...row }) => (
            <OptionRow
              key={key}
              {...row}
              mark={<Icon icon={made ? GitBranchPlus : GitBranch} color="cream-muted" />}
            />
          ))}
          {rows.length > MOST_SHOWN ? (
            <Text
              size="meta"
              tone="muted"
              className="px-4 py-2"
            >{`${rows.length - MOST_SHOWN} more. Search to find them.`}</Text>
          ) : null}
          {rows.length ? null : (
            <Text tone="muted" className="px-4 py-2">
              No branches match.
            </Text>
          )}
        </>
      ) : (
        <PaneLoading label="Reading the branches" problem={unread} onRetry={() => void reload()} />
      )}
    </BottomSheet>
  );
}

/** Switches a workspace's checkout to another branch, or makes one. */
export function BranchSheet({
  workspaceId,
  open,
  onClose,
}: {
  workspaceId: string;
  open: boolean;
  onClose: () => void;
}) {
  const { computer } = useWorkspace(workspaceId);
  const { doing, problem, run } = useDoing();
  const rowsOf = useMemo(() => {
    let read: { catalog: GitBranchCatalog; index: ReturnType<typeof branchIndex> } | undefined;
    return (catalog: GitBranchCatalog, query: string) => {
      if (read?.catalog !== catalog) read = { catalog, index: branchIndex(catalog) };
      return branchRows(read.index, query).map((row): Row => {
        const { label, description } = branchRowText(row);
        const change = branchChange(catalog, row);
        return {
          key: `${row.target.kind}:${row.target.name}`,
          label,
          line: description,
          made: row.target.kind === "new",
          selected: row.current,
          disabled: Boolean(doing) || (!change && !row.current),
          onPress: () => {
            if (!change) return onClose();
            void run("switch", async () => {
              await askWorkspace(workspaceId, "git.switch", { change });
              if (computer) void readTree(computer.id);
              onClose();
            });
          },
        };
      });
    };
  }, [computer, doing, onClose, run, workspaceId]);
  return (
    <Branches
      open={open}
      onClose={onClose}
      title="Switch branch"
      workspaceId={workspaceId}
      problem={problem}
      rowsOf={rowsOf}
    />
  );
}

/** Picks the branch a new worktree starts from, or the one it checks out. */
export function BranchChoiceSheet({
  workspaceId,
  open,
  onClose,
  mode,
  value,
  onPick,
}: {
  workspaceId: string;
  open: boolean;
  onClose: () => void;
  mode: "base" | "existing";
  value: string;
  onPick: (value: string) => void;
}) {
  return (
    <Branches
      open={open}
      onClose={onClose}
      title={mode === "base" ? "Start from" : "Branch"}
      workspaceId={workspaceId}
      rowsOf={(catalog, query) =>
        createBranchOptions(catalog, mode)
          .filter((item) => item.label.toLowerCase().includes(query.trim().toLowerCase()))
          .map((item) => ({
            key: item.ref,
            label: item.label,
            line: item.detail,
            selected: item.value === value,
            disabled: item.occupied || !allowedWorkspaceRef(item.value, mode),
            onPress: () => {
              onPick(item.value);
              onClose();
            },
          }))
      }
    />
  );
}
