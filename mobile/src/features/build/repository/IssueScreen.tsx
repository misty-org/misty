import type { IssueReactionPage } from "@misty-ui/shared/review";
import { forgeLabelName, forgeKindFromUrl, relativeTime } from "@misty/core/git/forgeWords";
import { issuePrompt, issueTask } from "@misty/core/git/issueDraft";
import type { ForgeIssue } from "@misty/core/git/repositoryTypes";
import { sourceBranch, sourceName } from "@misty/core/workspaces/workspaceName";
import {
  ActionSheet,
  afterSheet,
  Badge,
  GroupRow,
  IconButton,
  KeyboardPage,
  Markdown,
  RowGroup,
  SectionHeading,
  Text,
  keyboardDismissMode,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import {
  CircleCheck,
  CircleDot,
  Ellipsis,
  ExternalLink,
  FolderGit2,
  Link2,
  ListPlus,
  MessageSquarePlus,
  Pencil,
  Tag,
  Users,
} from "lucide-react-native";
import { useState } from "react";
import { Linking, RefreshControl, ScrollView, View } from "react-native";
import { askWorkspace, useAsked, useDoing } from "@/state/asked";
import { isActive, useTasks } from "@/state/taskStore";
import type { Pages } from "@/app/shell/pages";
import { NewConversationSheet } from "@/features/build/NewConversationSheet";
import { AskedPage, useWorkspace } from "./AskedPage";
import { Byline } from "./Byline";
import { CommentAnswers } from "./CommentAnswers";
import { CommentBox } from "./CommentBox";
import { isOpen, providerOf, targetOf, type ForgeItem } from "./forgeItem";
import { ForgeLabels } from "./ForgeLabels";
import { ItemFieldSheet } from "./ItemFieldSheet";
import { EditItemSheet, IssueStateSheet } from "./ItemSheets";

type Row = IssueReactionPage["rows"][number];
type Sheet = "menu" | "edit" | "state" | "labels" | "assignees" | "task" | "conversation";
const copy = (text: string) => void Clipboard.setStringAsync(text);

export function IssueScreen({ route, navigation }: NativeStackScreenProps<Pages, "Issue">) {
  const { workspaceId, number, filter, url } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const asked = useAsked(computer?.id, "issues.get", {
    workspace: workspaceId,
    number,
    filter,
    url,
  });
  // Closing it moves it to another list, where it is read again.
  const [last, setLast] = useState<ForgeIssue>();
  if (asked.answer && asked.answer !== last) setLast(asked.answer);
  const issue = asked.answer ?? last;
  const [sheet, setSheet] = useState<Sheet>();
  const teams = useTasks((state) => state.teams).filter(isActive);
  const { problem, run } = useDoing();
  const close = () => setSheet(undefined);
  const next = (to: Sheet) => afterSheet(() => setSheet(to));
  const provider = issue && providerOf(issue);
  const open = issue && isOpen(issue);
  const item: ForgeItem | undefined = issue && {
    kind: "issue",
    number,
    url: issue.url,
    headSha: null,
    state: issue.state,
  };
  const makeTask = (teamId: string) => {
    const team = teams.find((each) => each.id === teamId);
    if (!issue || !team) return;
    void run("task", async () => {
      const made = await useTasks
        .getState()
        .create(team.space_id, { team_id: team.id, ...issueTask(issue) });
      navigation.navigate("Task", { id: made.id, spaceId: team.space_id });
    });
  };
  return (
    <>
      <AskedPage
        title={`#${number}`}
        line={where}
        onBack={navigation.goBack}
        label="Reading the issue"
        computer={computer}
        asked={{ ...asked, answer: issue }}
        problem={problem}
        actions={<IconButton label="More" icon={Ellipsis} onPress={() => setSheet("menu")} />}
      >
        {(found) => (
          <Issue
            issue={found}
            workspaceId={workspaceId}
            onRefresh={asked.reload}
            onField={provider && open ? setSheet : undefined}
          />
        )}
      </AskedPage>
      {issue && item ? (
        <>
          <ActionSheet
            open={sheet === "menu"}
            onClose={close}
            label={`Issue ${number}`}
            rows={[
              {
                label: "Start a conversation",
                icon: MessageSquarePlus,
                onPress: () => next("conversation"),
              },
              {
                label: "New worktree for it",
                icon: FolderGit2,
                onPress: () =>
                  navigation.navigate("NewWorktree", {
                    workspaceId,
                    branch: sourceBranch(
                      sourceName({ key: `issue-${number}`, title: issue.title }),
                    ),
                  }),
              },
              ...(teams.length
                ? [{ label: "Make a task from it", icon: ListPlus, onPress: () => next("task") }]
                : []),
              ...(provider
                ? [
                    {
                      label: "Edit title and description",
                      icon: Pencil,
                      onPress: () => next("edit"),
                    },
                  ]
                : []),
              ...(issue.url
                ? [
                    { label: "Copy link", icon: Link2, onPress: () => copy(issue.url) },
                    {
                      label: `Open on ${forgeLabelName(forgeKindFromUrl(issue.url))}`,
                      icon: ExternalLink,
                      onPress: () => void Linking.openURL(issue.url),
                    },
                  ]
                : []),
              open
                ? {
                    label: "Close issue",
                    icon: CircleCheck,
                    danger: true,
                    onPress: () => next("state"),
                  }
                : { label: "Reopen issue", icon: CircleDot, onPress: () => next("state") },
            ]}
          />
          <EditItemSheet
            open={sheet === "edit"}
            item={item}
            workspaceId={workspaceId}
            onClose={close}
          />
          <IssueStateSheet
            open={sheet === "state"}
            item={item}
            workspaceId={workspaceId}
            onClose={close}
            onMoved={(to) => filter !== "all" && navigation.setParams({ filter: to })}
          />
          <ItemFieldSheet
            field={sheet === "labels" || sheet === "assignees" ? sheet : undefined}
            item={item}
            workspaceId={workspaceId}
            onClose={close}
          />
          <ActionSheet
            open={sheet === "task"}
            onClose={close}
            label="Make a task in"
            rows={teams.map((team) => ({
              label: team.name,
              detail: team.key,
              onPress: () => makeTask(team.id),
            }))}
          />
          <NewConversationSheet
            open={sheet === "conversation"}
            prompt={issuePrompt(issue)}
            workspaceId={workspaceId}
            onClose={close}
            onStarted={(id) => navigation.navigate("Conversation", { id })}
          />
        </>
      ) : null}
    </>
  );
}

function Issue({
  issue,
  workspaceId,
  onRefresh,
  onField,
}: {
  issue: ForgeIssue;
  workspaceId: string;
  onRefresh: () => Promise<unknown>;
  onField?: (field: "labels" | "assignees") => void;
}) {
  const { computer } = useWorkspace(workspaceId);
  const [refreshing, setRefreshing] = useState(false);
  const target = { number: issue.number, url: issue.url, headSha: null };
  // Only GitHub's can be read, and the issue is shown without them when they can't be.
  const answered = useAsked(
    computer?.id,
    "issues.reactions",
    providerOf(issue) === "GitHub" ? { workspace: workspaceId, ...target } : undefined,
  ).answer;
  const rows = answered?.title === issue.title ? answered.rows : [];
  const open = isOpen(issue);
  const comments = issue.comments ?? [];
  return (
    <KeyboardPage
      reading
      foot={
        <CommentBox
          onPost={(body) =>
            askWorkspace(workspaceId, "issues.comment", { number: issue.number, body })
          }
        />
      }
    >
      <ScrollView
        className="flex-1"
        contentContainerClassName="w-full max-w-3xl self-center gap-5 py-4"
        keyboardDismissMode={keyboardDismissMode}
        keyboardShouldPersistTaps="handled"
        refreshControl={
          <RefreshControl
            refreshing={refreshing}
            onRefresh={() => {
              setRefreshing(true);
              void onRefresh().finally(() => setRefreshing(false));
            }}
          />
        }
      >
        <View className="gap-3 px-4">
          <Text selectable size="page" tone="bright" weight="semibold">
            {issue.title}
          </Text>
          <Byline
            author={issue.author}
            words={issue.createdAt ? `opened ${relativeTime(issue.createdAt)}` : undefined}
          />
          <View className="flex-row flex-wrap items-center gap-1.5">
            <Badge label={open ? "Open" : "Closed"} tone={open ? "green" : "violet"} />
            <ForgeLabels labels={issue.labels} colors={issue.labelColors} />
          </View>
        </View>
        <RowGroup>
          <GroupRow
            icon={Tag}
            label="Labels"
            value={issue.labels.length ? String(issue.labels.length) : "None"}
            acts
            onPress={onField ? () => onField("labels") : undefined}
          />
          <GroupRow
            icon={Users}
            label="Assignees"
            value={issue.assignees?.join(", ") || "None"}
            acts
            onPress={onField ? () => onField("assignees") : undefined}
          />
        </RowGroup>
        <View className="gap-2 px-4">
          {issue.body?.trim() ? (
            <Markdown text={issue.body} onCopy={copy} />
          ) : (
            <Text tone="muted">No description provided.</Text>
          )}
          <Answers
            row={rows[0]?.body === (issue.body ?? "") ? rows[0] : undefined}
            item={{ kind: "issue", state: issue.state, ...target }}
            workspaceId={workspaceId}
          />
        </View>
        <View className="gap-1">
          <SectionHeading title="Activity" count={comments.length || undefined} />
          {comments.map((comment) => (
            <View key={comment.id} className="gap-1.5 px-4 py-2">
              <Byline author={comment.author} words={relativeTime(comment.createdAt)} />
              <Markdown text={comment.body} onCopy={copy} />
              <Answers
                comment
                row={rows.find(
                  (row, at) => at > 0 && row.id === comment.id && row.body === comment.body,
                )}
                item={{ kind: "issue", state: issue.state, ...target }}
                workspaceId={workspaceId}
              />
            </View>
          ))}
          {comments.length ? null : (
            <Text tone="muted" className="px-4">
              No comments yet.
            </Text>
          )}
        </View>
      </ScrollView>
    </KeyboardPage>
  );
}

/** What people answered the issue or one of its comments with, and what its writer can do to it. */
function Answers({
  row,
  comment,
  item,
  workspaceId,
}: {
  row?: Row;
  comment?: boolean;
  item: ForgeItem;
  workspaceId: string;
}) {
  if (!row) return null;
  const target = targetOf(item);
  return (
    <CommentAnswers
      id={row.id}
      body={row.body}
      summary={row.summary}
      canUpdate={comment && row.canUpdate}
      canDelete={comment && row.canDelete}
      where="the issue"
      onReact={(change) => askWorkspace(workspaceId, "issues.react", { ...target, change })}
      onChange={(change) =>
        askWorkspace(workspaceId, "issues.comment.change", { ...target, change })
      }
    />
  );
}
