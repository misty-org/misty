import { Archive, ArchiveRestore, GitBranch, Pin, PinOff, WifiOff } from "lucide-react";
import { Badge, Checkbox, IconButton, Pressable, RowItem, RowTools, Text } from "@misty/ui";
import type { BuildThread } from "./build_threads";
import { hostNameOf, repoNameOf } from "./build_history_filter";
import { engineIcon } from "./workspaces/WorkspaceEngineIcon";

function formatShortDate(ms: number): string {
  if (!ms) return "";
  return new Date(ms).toLocaleDateString(undefined, { month: "short", day: "numeric" });
}

/** One chat in Build's history. */
export function BuildHistoryRow({
  thread,
  checked,
  onToggle,
  onOpen,
  onTogglePin,
  onToggleArchive,
}: {
  thread: BuildThread;
  checked: boolean;
  onToggle(): void;
  onOpen(): void;
  onTogglePin(): void;
  onToggleArchive(): void;
}) {
  return (
    <RowItem multiline hover="row" selected={checked}>
      <Checkbox
        aria-label={`Select ${thread.title}`}
        checked={checked}
        onCheckedChange={onToggle}
      />
      <span className="flex shrink-0 items-center">
        {thread.engine ? engineIcon(thread.engine) : null}
      </span>
      <Pressable className="flex min-w-0 flex-1 flex-col" onClick={onOpen}>
        <span className="flex min-w-0 items-center gap-1.5">
          {thread.pinned ? <Pin className="text-tone-amber" aria-hidden="true" /> : null}
          <Text size="meta" weight="medium">
            {thread.title}
          </Text>
          {thread.archived ? <Badge variant="outline">Archived</Badge> : null}
          {thread.remoteOnly ? <WifiOff className="text-tone-amber" aria-hidden="true" /> : null}
        </span>
        <span className="flex min-w-0 items-center gap-1.5 overflow-hidden pt-0.5">
          <Text size="caption" tone="muted">
            {`${repoNameOf(thread)}, ${hostNameOf(thread)}`}
          </Text>
          {thread.worktreeBranch ? (
            <Badge tone="blue">
              <GitBranch aria-hidden="true" />
              {thread.worktreeBranch}
            </Badge>
          ) : null}
          {(thread.labels ?? []).map((label) => (
            <Badge key={label.id} variant="outline">
              {label.name}
            </Badge>
          ))}
        </span>
      </Pressable>
      <Text size="caption" tone="muted" className="shrink-0 tabular-nums">
        {formatShortDate(thread.updatedAt)}
      </Text>
      <RowTools reveal="always">
        <IconButton label={thread.pinned ? "Unpin" : "Pin"} onClick={onTogglePin}>
          {thread.pinned ? <PinOff /> : <Pin />}
        </IconButton>
        <IconButton label={thread.archived ? "Restore" : "Archive"} onClick={onToggleArchive}>
          {thread.archived ? <ArchiveRestore /> : <Archive />}
        </IconButton>
      </RowTools>
    </RowItem>
  );
}
