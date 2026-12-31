import { useState } from "react";
import {
  ArrowUp,
  PanelsTopLeft,
  CircleCheck,
  CircleDot,
  ExternalLink,
  Link2,
  ListPlus,
  RefreshCw,
} from "lucide-react";
import {
  ActionBar,
  GitHubItemFields,
  type ItemFieldSource,
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  Pressable,
  SectionHeading,
  Surface,
  Text,
  Textarea,
  notify,
  type ActionBarItem,
  type ForgeKind,
} from "@misty-ui/desktop";
import { relativeTime } from "@misty/work/git/forgeWords";
import type { ForgeIssue } from "@/features/agents/projectRepository";
import { openExternalLink } from "@/shared/platform/openExternalLink";
import { ForgeUserAvatar, ForgeMarkdown, ForgeLabelBadge, IssueStateIcon } from "./ForgeVisuals";
import { useIssueReactions } from "./IssueReactions";
import { issueSubmitShortcut } from "./IssueDialog";

export function IssueOverview({
  issue,
  privateLinks,
  fields,
  forge,
  repoLabel,
  onCreateTask,
  onStartWorkspace,
  load,
  updatingState,
  setIssueState,
  commenting,
  comment,
  setComment,
  submitComment,
}: {
  issue: ForgeIssue;
  privateLinks?: React.ReactNode;
  fields?: ItemFieldSource;
  forge: ForgeKind;
  repoLabel: string;
  onCreateTask?(): void;
  onStartWorkspace?(): void;
  load(): void;
  updatingState: boolean;
  setIssueState(next: "open" | "closed"): void;
  commenting: boolean;
  comment: string;
  setComment(value: string): void;
  submitComment(): void;
}) {
  const reactions = useIssueReactions(fields, issue, load);
  const [descOpen, setDescOpen] = useState(true);
  const [activityOpen, setActivityOpen] = useState(true);
  const [statusTarget, setStatusTarget] = useState<string>();
  const closed = issue.state.toLowerCase() === "closed";
  const stateLabel = closed ? "Closed" : "Open";
  const stateMenu = (
    <MenuRadioGroup
      value={closed ? "closed" : "open"}
      onValueChange={(next) => {
        if (next !== "open" && next !== "closed") return;
        if (fields) {
          if (fields.state !== next && fields.current()) setStatusTarget(fields.key);
        } else if (/^https:\/\/(?:github|gitlab)\.com\//i.test(issue.url)) {
          // A changed owner or checkout cannot downgrade a verified provider
          // transition to the older number-only command.
          notify({
            tone: "error",
            message: "Refresh the linked issue before changing its status.",
          });
        } else setIssueState(next);
      }}
    >
      <MenuRadioItem value="open" label="Open" />
      <MenuRadioItem value="closed" label="Closed" />
    </MenuRadioGroup>
  );
  const copy = async () => {
    try {
      await navigator.clipboard.writeText(issue.url);
      notify({ message: "Copied issue link." });
    } catch {
      notify({ message: "Couldn't copy issue link.", tone: "error" });
    }
  };
  const actions: ActionBarItem[] = [
    {
      id: "status",
      priority: 4,
      label: stateLabel,
      icon: closed ? CircleCheck : CircleDot,
      menu: stateMenu,
      disabled: updatingState,
      render: (mode) => (
        <DropdownMenu>
          <MenuTrigger
            label={"Issue status, " + stateLabel}
            value={stateLabel}
            icon={<IssueStateIcon state={issue.state} />}
            iconOnly={mode === "icon"}
            variant="secondary"
            disabled={updatingState}
          />
          <DropdownMenuContent align="end">{stateMenu}</DropdownMenuContent>
        </DropdownMenu>
      ),
    },
  ];
  if (onCreateTask)
    actions.push({
      id: "task",
      priority: 2,
      label: "Create Misty task from issue",
      icon: ListPlus,
      onSelect: onCreateTask,
      render: () => (
        <IconButton label="Create Misty task from issue" onClick={onCreateTask}>
          <ListPlus />
        </IconButton>
      ),
    });
  if (onStartWorkspace)
    actions.push({
      id: "workspace",
      priority: 3,
      label: "Start workspace from issue",
      icon: PanelsTopLeft,
      onSelect: onStartWorkspace,
      render: () => (
        <IconButton label="Start workspace from issue" onClick={onStartWorkspace}>
          <PanelsTopLeft />
        </IconButton>
      ),
    });
  if (issue.url)
    actions.push({
      id: "copy",
      priority: 1,
      label: "Copy issue link",
      icon: Link2,
      onSelect: copy,
      render: () => (
        <IconButton label="Copy issue link" onClick={() => void copy()}>
          <Link2 />
        </IconButton>
      ),
    });
  actions.push({
    id: "refresh",
    priority: 0,
    label: "Refresh issue",
    icon: RefreshCw,
    onSelect: load,
    render: () => (
      <IconButton label="Refresh issue" onClick={load}>
        <RefreshCw />
      </IconButton>
    ),
  });
  return (
    <div className="@container flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="misty-scrollbar-stable flex min-h-0 flex-1 flex-col gap-5 overflow-y-auto p-4 @md:px-6">
        <div className="flex shrink-0 flex-col gap-2 @md:flex-row @md:items-center @md:justify-between">
          <Pressable
            wash="text"
            disabled={!issue.url}
            onClick={() => void openExternalLink(issue.url)}
            className="inline-flex min-w-0 items-center gap-1.5"
          >
            {repoLabel && (
              <Text full size="meta" tone="muted" className="min-w-0">
                {repoLabel}
              </Text>
            )}
            <Text size="meta" tone="bright" className="shrink-0 tabular-nums">
              #{issue.number}
            </Text>
            {issue.url && <ExternalLink aria-hidden />}
          </Pressable>
          <ActionBar width="content" label="Issue actions" items={actions} />
        </div>
        {privateLinks}
        {fields && (
          <GitHubItemFields
            key={fields.key}
            source={fields}
            onRefresh={load}
            onStatusClose={
              statusTarget === fields.key ? () => setStatusTarget(undefined) : undefined
            }
          />
        )}
        <div className="flex shrink-0 flex-col gap-2">
          <Text size="title" weight="semibold" tone="bright" wrap>
            {issue.title}
          </Text>
          <div className="flex min-w-0 items-center gap-2">
            <ForgeUserAvatar login={issue.author} forge={forge} size="xs" />
            <Text size="meta" weight="medium" tone="bright">
              {issue.author || "unknown"}
            </Text>
            {issue.createdAt && (
              <Text size="meta" tone="muted">
                opened {relativeTime(issue.createdAt)}
              </Text>
            )}
          </div>
        </div>
        <div className="grid shrink-0 grid-cols-[auto_minmax(0,1fr)] items-center gap-3">
          <Text size="meta" tone="muted">
            Labels
          </Text>
          <div className="flex min-w-0 items-center gap-1.5 overflow-x-auto">
            {issue.labels.length ? (
              issue.labels.map((label) => (
                <ForgeLabelBadge
                  key={label}
                  name={label}
                  color={issue.labelColors?.[label]}
                  className="shrink-0"
                />
              ))
            ) : (
              <Text size="meta" tone="muted">
                None
              </Text>
            )}
          </div>
          <Text size="meta" tone="muted">
            Assignees
          </Text>
          <div className="flex min-w-0 items-center gap-2 overflow-x-auto">
            {issue.assignees?.length ? (
              issue.assignees.map((login) => (
                <span key={login} className="inline-flex shrink-0 items-center gap-1.5">
                  <ForgeUserAvatar login={login} forge={forge} size="glyph" />
                  <Text size="meta">{login}</Text>
                </span>
              ))
            ) : (
              <Text size="meta" tone="muted">
                None
              </Text>
            )}
          </div>
        </div>
        <div className="flex shrink-0 flex-col gap-2">
          <SectionHeading
            title="Description"
            kind="label"
            open={descOpen}
            onOpenChange={setDescOpen}
          />
          {descOpen &&
            (issue.body?.trim() ? (
              <ForgeMarkdown text={issue.body} />
            ) : (
              <Text size="meta" tone="muted">
                No description provided.
              </Text>
            ))}
          {descOpen && reactions()}
        </div>
        <div className="flex shrink-0 flex-col gap-3">
          <SectionHeading
            title="Activity"
            count={issue.comments?.length || undefined}
            kind="label"
            open={activityOpen}
            onOpenChange={setActivityOpen}
          />
          {activityOpen &&
            (issue.comments?.length ? (
              issue.comments.map((item) => (
                <Surface
                  key={item.id}
                  tone="faint"
                  edge="hairline"
                  radius="xl"
                  className="flex min-w-0 flex-col gap-2 p-3"
                >
                  <div className="flex min-w-0 items-center gap-2">
                    <ForgeUserAvatar login={item.author} forge={forge} size="xs" />
                    <Text size="meta" weight="medium" tone="bright">
                      {item.author}
                    </Text>
                    {item.createdAt && (
                      <Text size="caption" tone="muted">
                        {relativeTime(item.createdAt)}
                      </Text>
                    )}
                  </div>
                  <ForgeMarkdown text={item.body} />
                  {reactions(item)}
                </Surface>
              ))
            ) : (
              <Text size="meta" tone="muted">
                No comments yet.
              </Text>
            ))}
        </div>
      </div>
      <div className="shrink-0 p-4 pt-2">
        <Surface tone="card" edge="field" radius="xl" className="flex min-w-0 flex-col gap-2 p-2.5">
          <Textarea
            rows={2}
            aria-label="Leave a comment"
            placeholder="Leave a comment"
            className="resize-none border-0 bg-transparent p-1"
            value={comment}
            disabled={commenting}
            onChange={(event) => setComment(event.target.value)}
            onKeyDown={(event) => {
              if (issueSubmitShortcut(event, true)) {
                event.preventDefault();
                submitComment();
              }
            }}
          />
          <div className="flex justify-end">
            <IconButton
              label="Post comment"
              variant={comment.trim() ? "primary" : "secondary"}
              disabled={commenting || !comment.trim()}
              onClick={submitComment}
            >
              <ArrowUp />
            </IconButton>
          </div>
        </Surface>
      </div>
    </div>
  );
}
