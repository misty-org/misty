import { commentCanSave, reactions, type CommentReactionSummary, type IssueReactionPage, type ReactionKind } from "@misty/ui/review";
import { forgeLabelName, forgeKindFromUrl, relativeTime } from "@misty/work/git/forge_words";
import { issuePrompt, issueTask } from "@misty/work/git/issue_draft";
import type { ForgeIssue } from "@misty/work/git/repository_types";
import { sourceBranch, sourceName } from "@misty/work/workspaces/workspace_name";
import { ActionSheet, afterSheet, Badge, ConfirmSheet, Field, GroupRow, IconButton, KeyboardPage, Markdown, ReactionChip, RowGroup, SectionHeading, Text, keyboardDismissMode } from "@misty/ui-native";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import * as Clipboard from "expo-clipboard";
import { CircleCheck, CircleDot, Ellipsis, ExternalLink, FolderGit2, Link2, ListPlus, MessageSquarePlus, Pencil, SmilePlus, Tag, Trash2, Users } from "lucide-react-native";
import { useState } from "react";
import { Linking, RefreshControl, ScrollView, View } from "react-native";
import { askWorkspace, useAsked, useDoing } from "@/model/asked";
import { isActive, useTasks } from "@/model/task_store";
import type { Pages } from "@/shell/pages";
import { NewConversationSheet } from "@/work/NewConversationSheet";
import { AskedPage, useWorkspace } from "./AskedPage";
import { Byline } from "./Byline";
import { CommentBox } from "./CommentBox";
import { isOpen, providerOf, targetOf, type ForgeItem } from "./forge_item";
import { ForgeLabels } from "./ForgeLabels";
import { ItemFieldSheet } from "./ItemFieldSheet";
import { EditItemSheet, IssueStateSheet } from "./ItemSheets";

type Row = IssueReactionPage["rows"][number];
type Sheet = "menu" | "edit" | "state" | "labels" | "assignees" | "task" | "conversation";
const copy = (text: string) => void Clipboard.setStringAsync(text);

export function IssueScreen({ route, navigation }: NativeStackScreenProps<Pages, "Issue">) {
  const { workspaceId, number, filter } = route.params;
  const { computer, where } = useWorkspace(workspaceId);
  const asked = useAsked(computer?.id, "issues.get", { workspace: workspaceId, number, filter });
  // Closing it moves it to another list, where it is read again.
  const [last, setLast] = useState<ForgeIssue>();
  if (asked.answer && asked.answer !== last) setLast(asked.answer);
  const issue = asked.answer ?? last;
  const [sheet, setSheet] = useState<Sheet>();
  const projects = useTasks((state) => state.projects).filter(isActive);
  const { problem, run } = useDoing();
  const close = () => setSheet(undefined);
  const next = (to: Sheet) => afterSheet(() => setSheet(to));
  const provider = issue && providerOf(issue);
  const open = issue && isOpen(issue);
  const item: ForgeItem | undefined = issue && { kind: "issue", number, url: issue.url, headSha: null, state: issue.state };
  const makeTask = (projectId: string) => {
    const project = projects.find((each) => each.id === projectId);
    if (!issue || !project) return;
    void run("task", async () => {
      const made = await useTasks.getState().create(project.space_id, { project_id: project.id, ...issueTask(issue) });
      navigation.navigate("Task", { id: made.id, spaceId: project.space_id });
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
        {(found) => <Issue issue={found} workspaceId={workspaceId} onRefresh={asked.reload} onField={provider && open ? setSheet : undefined} />}
      </AskedPage>
      {issue && item ? (
        <>
          <ActionSheet
            open={sheet === "menu"}
            onClose={close}
            label={`Issue ${number}`}
            rows={[
              { label: "Start a conversation", icon: MessageSquarePlus, onPress: () => next("conversation") },
              { label: "New worktree for it", icon: FolderGit2, onPress: () => navigation.navigate("NewWorktree", { workspaceId, branch: sourceBranch(sourceName({ key: `issue-${number}`, title: issue.title })) }) },
              ...(projects.length ? [{ label: "Make a task from it", icon: ListPlus, onPress: () => next("task") }] : []),
              ...(provider ? [{ label: "Edit title and description", icon: Pencil, onPress: () => next("edit") }] : []),
              ...(issue.url
                ? [
                    { label: "Copy link", icon: Link2, onPress: () => copy(issue.url) },
                    { label: `Open on ${forgeLabelName(forgeKindFromUrl(issue.url))}`, icon: ExternalLink, onPress: () => void Linking.openURL(issue.url) },
                  ]
                : []),
              open ? { label: "Close issue", icon: CircleCheck, danger: true, onPress: () => next("state") } : { label: "Reopen issue", icon: CircleDot, onPress: () => next("state") },
            ]}
          />
          <EditItemSheet open={sheet === "edit"} item={item} workspaceId={workspaceId} onClose={close} />
          <IssueStateSheet open={sheet === "state"} item={item} workspaceId={workspaceId} onClose={close} onMoved={(to) => filter !== "all" && navigation.setParams({ filter: to })} />
          <ItemFieldSheet field={sheet === "labels" || sheet === "assignees" ? sheet : undefined} item={item} workspaceId={workspaceId} onClose={close} />
          <ActionSheet open={sheet === "task"} onClose={close} label="Make a task in" rows={projects.map((project) => ({ label: project.name, detail: project.key, onPress: () => makeTask(project.id) }))} />
          <NewConversationSheet open={sheet === "conversation"} prompt={issuePrompt(issue)} workspaceId={workspaceId} onClose={close} onStarted={(id) => navigation.navigate("Conversation", { id })} />
        </>
      ) : null}
    </>
  );
}

function Issue({ issue, workspaceId, onRefresh, onField }: { issue: ForgeIssue; workspaceId: string; onRefresh: () => Promise<unknown>; onField?: (field: "labels" | "assignees") => void }) {
  const { computer } = useWorkspace(workspaceId);
  const [refreshing, setRefreshing] = useState(false);
  const target = { number: issue.number, url: issue.url, headSha: null };
  // Only GitHub's can be read, and the issue is shown without them when they can't be.
  const answered = useAsked(computer?.id, "issues.reactions", providerOf(issue) === "GitHub" ? { workspace: workspaceId, ...target } : undefined).answer;
  const rows = answered?.title === issue.title ? answered.rows : [];
  const open = isOpen(issue);
  const comments = issue.comments ?? [];
  return (
    <KeyboardPage foot={<CommentBox onPost={(body) => askWorkspace(workspaceId, "issues.comment", { number: issue.number, body })} />}>
      <ScrollView
        className="flex-1"
        contentContainerClassName="gap-5 py-4"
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
          <Text selectable size="page" tone="bright" weight="semibold">{issue.title}</Text>
          <Byline author={issue.author} words={issue.createdAt ? `opened ${relativeTime(issue.createdAt)}` : undefined} />
          <View className="flex-row flex-wrap items-center gap-1.5">
            <Badge label={open ? "Open" : "Closed"} tone={open ? "green" : "violet"} />
            <ForgeLabels labels={issue.labels} colors={issue.labelColors} />
          </View>
        </View>
        <RowGroup>
          <GroupRow icon={Tag} label="Labels" value={issue.labels.length ? String(issue.labels.length) : "None"} acts onPress={onField ? () => onField("labels") : undefined} />
          <GroupRow icon={Users} label="Assignees" value={issue.assignees?.join(", ") || "None"} acts onPress={onField ? () => onField("assignees") : undefined} />
        </RowGroup>
        <View className="gap-2 px-4">
          {issue.body?.trim() ? <Markdown text={issue.body} onCopy={copy} /> : <Text tone="muted">No description provided.</Text>}
          <Answers row={rows[0]?.body === (issue.body ?? "") ? rows[0] : undefined} item={{ kind: "issue", state: issue.state, ...target }} workspaceId={workspaceId} />
        </View>
        <View className="gap-1">
          <SectionHeading title="Activity" count={comments.length || undefined} />
          {comments.map((comment) => (
            <View key={comment.id} className="gap-1.5 px-4 py-2">
              <Byline author={comment.author} words={relativeTime(comment.createdAt)} />
              <Markdown text={comment.body} onCopy={copy} />
              <Answers comment row={rows.find((row, at) => at > 0 && row.id === comment.id && row.body === comment.body)} item={{ kind: "issue", state: issue.state, ...target }} workspaceId={workspaceId} />
            </View>
          ))}
          {comments.length ? null : <Text tone="muted" className="px-4">No comments yet.</Text>}
        </View>
      </ScrollView>
    </KeyboardPage>
  );
}

const given = (summary: CommentReactionSummary, kind: ReactionKind) => summary.items.find((item) => item.content === kind);

/** What people answered the issue or one of its comments with, and what its writer can do to it. */
function Answers({ row, comment, item, workspaceId }: { row?: Row; comment?: boolean; item: ForgeItem; workspaceId: string }) {
  const [sheet, setSheet] = useState<"react" | "edit" | "delete">();
  const [body, setBody] = useState("");
  const { doing, problem, run } = useDoing();
  if (!row) return null;
  const { summary } = row;
  const target = targetOf(item);
  const base = { commentId: row.id, revision: summary.revision };
  const react = (content: ReactionKind) =>
    void run(content, () => askWorkspace(workspaceId, "issues.react", { ...target, change: { ...base, content, reacted: !given(summary, content)?.viewerHasReacted } }));
  const close = () => setSheet(undefined);
  return (
    <View className="gap-1.5">
      <View className="flex-row flex-wrap items-center gap-1.5">
        {reactions.map(([kind, mark]) => {
          const found = given(summary, kind);
          return found?.count ? <ReactionChip key={kind} emoji={mark} count={found.count} mine={found.viewerHasReacted} onToggle={() => doing || react(kind)} /> : null;
        })}
        <IconButton label="React" icon={SmilePlus} disabled={Boolean(doing)} onPress={() => setSheet("react")} />
        {comment && row.canUpdate ? <IconButton label="Edit comment" icon={Pencil} onPress={() => { setBody(row.body); setSheet("edit"); }} /> : null}
        {comment && row.canDelete ? <IconButton label="Delete comment" icon={Trash2} onPress={() => setSheet("delete")} /> : null}
      </View>
      {problem ? <Text size="meta" tone="danger">{problem}</Text> : null}
      <ActionSheet
        open={sheet === "react"}
        onClose={close}
        label={`React as @${summary.viewer}`}
        rows={reactions.map(([kind, mark, name]) => ({ label: `${mark}  ${name.charAt(0).toUpperCase()}${name.slice(1)}`, selected: Boolean(given(summary, kind)?.viewerHasReacted), onPress: () => react(kind) }))}
      />
      <ConfirmSheet
        open={sheet === "edit"}
        onClose={close}
        title="Edit comment"
        confirm="Save"
        disabled={!commentCanSave(body, row.body)}
        onConfirm={() => askWorkspace(workspaceId, "issues.comment.change", { ...target, change: { kind: "edit", ...base, body: body.trim() } })}
      >
        <Field multiline label="Comment" value={body} onChangeText={setBody} className="max-h-64 min-h-24" />
      </ConfirmSheet>
      <ConfirmSheet
        open={sheet === "delete"}
        onClose={close}
        title="Delete this comment?"
        body="It goes for good, for everyone who can see the issue."
        confirm="Delete"
        danger
        onConfirm={() => askWorkspace(workspaceId, "issues.comment.change", { ...target, change: { kind: "delete", ...base } })}
      />
    </View>
  );
}
