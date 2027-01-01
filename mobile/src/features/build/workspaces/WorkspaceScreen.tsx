import { checkoutNote } from "@misty/core/workspaces/worktreeNames";
import {
  EmptyState,
  GroupRow,
  IconButton,
  NavRow,
  Icon,
  Notice,
  PageHeader,
  RowGroup,
  SectionHeading,
  Spinner,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Ellipsis,
  FileDiff,
  Folder,
  FolderGit2,
  GitBranch,
  GitCommitHorizontal,
  GitPullRequest,
  Play,
  Plus,
  SquareTerminal,
  CircleDot,
} from "lucide-react-native";
import { useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useAsked, useDoing, workspaceGone } from "@/state/asked";
import { currentSpaceId } from "@/state/chatStore";
import { useStore } from "@/state/store";
import { askWorkspaces, useWorkspaceTree } from "@/state/workspaceStore";
import type { Workspace } from "@/state/types";
import { useWorkspace } from "@/features/build/repository/AskedPage";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { ConversationRow } from "@/features/build/ConversationRow";
import { NewConversationSheet } from "@/features/build/NewConversationSheet";
import { BranchSheet } from "./BranchSheet";
import { KeptWorkspace } from "./KeptWorkspace";
import { ThreadList } from "./ThreadList";
import { WorkspaceMenu } from "./WorkspaceMenu";
import { CheckoutRow } from "./WorkspacesScreen";

/** A workspace: its branch, files and shell on its computer, its repository's other worktrees, and what was worked on in it. */
export function WorkspaceScreen({ route, navigation }: NativeStackScreenProps<Pages, "Workspace">) {
  const { workspace } = useWorkspace(route.params.id);
  if (workspace?.leftSpace) return <Kept workspace={workspace} navigation={navigation} />;
  if (workspace)
    return (
      <Opened
        key={workspace.id}
        workspace={workspace}
        problem={route.params.problem}
        navigation={navigation}
      />
    );
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Workspace" onBack={navigation.goBack} />
      <EmptyState title={workspaceGone} />
    </View>
  );
}

/** What was worked on in a workspace kept from a Space the person left. It is only read here, until it is brought back. */
function Kept({ workspace, navigation }: { workspace: Workspace; navigation: PagesNavigation }) {
  const { computer } = useWorkspace(workspace.id);
  const { bottom } = useSafeAreaInsets();
  const conversations = useStore((state) => state.conversations).filter(
    (item) => item.workspace_id === workspace.id,
  );
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title={workspace.name} line={computer?.name} onBack={navigation.goBack} />
      <ScrollView
        className="flex-1"
        contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-3"
        contentContainerStyle={{ paddingBottom: bottom + 18 }}
      >
        <KeptWorkspace workspace={workspace} className="mx-3" />
        <View>
          <SectionHeading title="Conversations" />
          {conversations.map((item) => (
            <ConversationRow
              key={item.id}
              conversation={item}
              onPress={() => navigation.navigate("Conversation", { id: item.id })}
            />
          ))}
          {conversations.length ? null : (
            <Text size="meta" tone="muted" className="px-4">
              Nothing was worked on in it.
            </Text>
          )}
        </View>
      </ScrollView>
    </View>
  );
}

function Opened({
  workspace,
  problem: made,
  navigation,
}: {
  workspace: Workspace;
  problem?: string;
  navigation: PagesNavigation;
}) {
  const { id } = workspace;
  const { computer } = useWorkspace(id);
  const { bottom } = useSafeAreaInsets();
  const tree = useWorkspaceTree(computer);
  const repository = tree.answer?.repositories.find(
    (item) => item.workspace === id || item.checkouts.some((each) => each.workspace === id),
  );
  const online = Boolean(computer?.online);
  const changes = useAsked(online && repository?.git ? computer?.id : undefined, "git.changes", {
    workspace: id,
    scope: "all",
  });
  const conversations = useStore((state) => state.conversations).filter(
    (item) => item.workspace_id === id,
  );
  const [threadId, setThreadId] = useState<string>();
  const [sheet, setSheet] = useState<"new" | "branch" | "menu">();
  const [told, setTold] = useState(made);
  const { doing, problem, setProblem, run } = useDoing();
  const close = () => setSheet(undefined);
  const others = repository?.checkouts.filter((item) => item.workspace !== id) ?? [];
  const wrong = problem ?? told;
  const count = changes.answer?.files.length;
  const name = computer?.name ?? "Its computer";
  const unread = tree.problem ?? (repository?.git ? changes.problem : undefined);
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={workspace.name}
        line={online ? name : `${name}, asleep or offline`}
        onBack={navigation.goBack}
        actions={
          online ? (
            <IconButton label="Workspace menu" icon={Ellipsis} onPress={() => setSheet("menu")} />
          ) : undefined
        }
      />
      <ScrollView
        className="flex-1"
        contentContainerClassName="w-full max-w-3xl self-center gap-4 pt-3"
        contentContainerStyle={{ paddingBottom: bottom + 18 }}
      >
        {wrong ? (
          <Notice
            tone="error"
            message={wrong}
            action={{
              label: "Dismiss",
              onPress: () => {
                setProblem(undefined);
                setTold(undefined);
              },
            }}
            className="mx-3"
          />
        ) : null}
        {online && unread ? (
          <Notice
            tone="error"
            message={unread}
            action={{
              label: "Try again",
              onPress: () => void Promise.all([tree.reload(), changes.reload()]),
            }}
            className="mx-3"
          />
        ) : null}
        {online ? (
          <RowGroup>
            {repository?.git ? (
              <>
                <GroupRow
                  icon={GitBranch}
                  label="Branch"
                  value={changes.answer?.status.branch}
                  acts
                  busy={!changes.answer && changes.loading}
                  onPress={() => setSheet("branch")}
                />
                <GroupRow
                  icon={FileDiff}
                  label="Changes"
                  value={
                    count === undefined
                      ? undefined
                      : count
                        ? `${count} ${count === 1 ? "file" : "files"}`
                        : "None"
                  }
                  onPress={() => navigation.navigate("Changes", { workspaceId: id })}
                />
              </>
            ) : null}
            <GroupRow
              icon={Folder}
              label="Files"
              onPress={() => navigation.navigate("Folder", { workspaceId: id, path: "" })}
            />
            <GroupRow
              icon={SquareTerminal}
              label="Terminal"
              onPress={() => navigation.navigate("Terminal", { workspaceId: id })}
            />
            <GroupRow
              icon={Play}
              label="Scripts"
              onPress={() => navigation.navigate("Scripts", { workspaceId: id })}
            />
            {repository?.git ? (
              <>
                <GroupRow
                  icon={GitCommitHorizontal}
                  label="Commits"
                  onPress={() => navigation.navigate("Commits", { workspaceId: id })}
                />
                {changes.answer?.forge ? (
                  <GroupRow
                    icon={GitPullRequest}
                    label="Pull requests"
                    onPress={() => navigation.navigate("PullRequests", { workspaceId: id })}
                  />
                ) : null}
                {changes.answer?.forge ? (
                  <GroupRow
                    icon={CircleDot}
                    label="Issues"
                    onPress={() => navigation.navigate("Issues", { workspaceId: id })}
                  />
                ) : null}
              </>
            ) : null}
          </RowGroup>
        ) : (
          <Notice
            message={`${name} is asleep or offline. Its files, branches and terminal can be used when it’s awake. A message you send waits for it.`}
            className="mx-3"
          />
        )}
        <ThreadList
          workspaceId={id}
          git={online && Boolean(repository?.git)}
          conversations={conversations}
          onOpen={(conversation) => navigation.navigate("Conversation", { id: conversation })}
          onNew={(thread) => {
            setThreadId(thread);
            setSheet("new");
          }}
        />
        {repository?.git ? (
          <View>
            <SectionHeading
              title="Other worktrees"
              end={
                <IconButton
                  label="New worktree"
                  icon={Plus}
                  onPress={() => navigation.navigate("NewWorktree", { workspaceId: id })}
                />
              }
            />
            {others.map((item) => {
              const open = () =>
                item.workspace
                  ? navigation.push("Workspace", { id: item.workspace })
                  : void run(item.id, async () =>
                      navigation.push("Workspace", {
                        id: (
                          await askWorkspaces(workspace.computerId, "workspaces.add", {
                            checkout: item.id,
                            space: workspace.spaceId ?? currentSpaceId(),
                          })
                        ).workspace.id,
                      }),
                    );
              const end =
                doing === item.id ? (
                  <Spinner />
                ) : checkoutNote(item) === "default" ? (
                  <Text size="meta" tone="muted">
                    Main folder
                  </Text>
                ) : undefined;
              return item.main ? (
                <NavRow
                  key={item.id}
                  mark={<Icon icon={FolderGit2} color="cream-muted" />}
                  label={item.name}
                  end={end}
                  onPress={open}
                />
              ) : (
                <CheckoutRow key={item.id} flat checkout={item} end={end} onPress={open} />
              );
            })}
            {others.length ? null : (
              <Text size="meta" tone="muted" className="px-4">
                A worktree is another folder of this repository on its own branch, so two agents
                don’t get in each other’s way.
              </Text>
            )}
          </View>
        ) : null}
      </ScrollView>
      <NewConversationSheet
        open={sheet === "new"}
        onClose={close}
        workspaceId={id}
        threadId={threadId}
        onStarted={(started) => navigation.navigate("Conversation", { id: started })}
      />
      <BranchSheet workspaceId={id} open={sheet === "branch"} onClose={close} />
      <WorkspaceMenu
        workspace={workspace}
        repository={repository?.workspace === id ? repository : undefined}
        open={sheet === "menu"}
        onClose={close}
        onProblem={(work) => void run("change", work)}
        onGone={navigation.goBack}
      />
    </View>
  );
}
