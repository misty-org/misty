import { spaceCan } from "@misty/live/spaces/spaceRights";
import type { SharedWorkspace } from "@misty/live/spaces/sharedWorkspaces";
import type { ListedCheckout, ListedRepository } from "@misty/core/workspaces/workspaceRequests";
import {
  ActionSheet,
  Button,
  EmptyState,
  Icon,
  IconButton,
  NavGroup,
  NavRow,
  Notice,
  PageHeader,
  SectionHeading,
  Spinner,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Archive,
  BrushCleaning,
  Folder,
  FolderGit2,
  GitBranch,
  Plus,
  RotateCcw,
  Ticket,
  Trash2,
  Users,
} from "lucide-react-native";
import { useEffect, useState, type ReactNode } from "react";
import { RefreshControl, ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useDoing } from "@/state/asked";
import { me, useChats } from "@/state/chatStore";
import { useShared } from "@/state/sharedStore";
import { useSpace } from "@/state/spaceStore";
import { useStore } from "@/state/store";
import {
  askWorkspaces,
  isHere,
  readTree,
  useWorkspaceList,
  useWorkspaces,
  useWorkspaceTree,
} from "@/state/workspaceStore";
import type { Computer } from "@/state/types";
import { SharedFaces } from "@/shared/SharedFaces";
import type { Pages } from "@/app/shell/pages";
import { WorkspaceMenu } from "./WorkspaceMenu";

const noShared: SharedWorkspace[] = [];

/** The open Space's repositories and folders on every computer. A sleeping computer's are named by the server. */
export function WorkspacesScreen({ navigation }: NativeStackScreenProps<Pages, "Workspaces">) {
  const computers = useStore((state) => state.computers);
  const kept = useStore((state) => state.workspaces).filter((item) => item.leftSpace);
  const spaceId = useChats((state) => state.spaceId);
  const space = useSpace(spaceId)?.space;
  const shared = useShared((state) => state.bySpace[spaceId]) ?? noShared;
  const sharedProblem = useShared((state) => state.problems[spaceId]);
  const { problem: unread, load } = useWorkspaceList();
  const { doing, problem, setProblem, run } = useDoing();
  const { bottom } = useSafeAreaInsets();
  const [refreshing, setRefreshing] = useState(false);
  const [showsArchivedShared, setShowsArchivedShared] = useState(false);
  useEffect(() => {
    void load();
    if (spaceId) void useShared.getState().load(spaceId);
  }, [load, spaceId]);
  const refresh = () => {
    setRefreshing(true);
    void Promise.all([load(), ...(spaceId ? [useShared.getState().load(spaceId)] : [])])
      .then(() =>
        Promise.all(computers.filter((item) => item.online).map((item) => readTree(item.id))),
      )
      .finally(() => setRefreshing(false));
  };
  const activeShared = shared.filter((item) => !item.archived_at);
  const archivedShared = shared.filter((item) => Boolean(item.archived_at));
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title="Workspaces"
        onBack={navigation.goBack}
        actions={
          <IconButton
            label="Add a workspace"
            icon={Plus}
            onPress={() => navigation.navigate("AddWorkspace")}
          />
        }
      />
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "Dismiss", onPress: () => setProblem(undefined) }}
          className="mx-3 mt-3"
        />
      ) : null}
      <ScrollView
        className="flex-1"
        contentContainerClassName="grow gap-3 pt-1"
        contentContainerStyle={{ paddingBottom: bottom + 18 }}
        refreshControl={<RefreshControl refreshing={refreshing} onRefresh={refresh} />}
      >
        {unread ? (
          <Notice
            tone="error"
            message={unread}
            action={{ label: "Try again", onPress: () => void load() }}
            className="mx-3 mt-2"
          />
        ) : null}
        {activeShared.length || archivedShared.length || sharedProblem ? (
          <View>
            <SectionHeading title="Shared" />
            {sharedProblem ? (
              <Notice
                tone="error"
                message={sharedProblem}
                action={{
                  label: "Try again",
                  onPress: () => spaceId && void useShared.getState().load(spaceId),
                }}
                className="mx-3 mb-1"
              />
            ) : null}
            {activeShared.map((item) => (
              <NavRow
                key={item.id}
                mark={<Icon icon={Users} color="cream-muted" />}
                label={item.name}
                hint={item.state === "stopped" ? "Stopped" : undefined}
                end={
                  item.state === "stopped" ? (
                    <Text size="meta" tone="waiting">
                      Stopped
                    </Text>
                  ) : (
                    <SharedFaces workspace={item} />
                  )
                }
                onPress={() => navigation.navigate("SharedWorkspace", { spaceId, id: item.id })}
              />
            ))}
            {archivedShared.length ? (
              <NavGroup
                title={`Archived (${archivedShared.length})`}
                open={showsArchivedShared}
                onToggle={() => setShowsArchivedShared((now) => !now)}
              >
                {showsArchivedShared
                  ? archivedShared.map((item) => {
                      const canManage =
                        item.created_by === me || Boolean(space && spaceCan(space, "space.rename"));
                      return (
                        <NavRow
                          key={item.id}
                          mark={<Icon icon={Archive} color="cream-muted" />}
                          label={item.name}
                          end={
                            doing === item.id ? (
                              <Spinner />
                            ) : canManage ? (
                              <Button
                                size="sm"
                                variant="quiet"
                                label="Restore"
                                disabled={Boolean(doing)}
                                onPress={() =>
                                  void run(item.id, () =>
                                    useShared.getState().change(item, { archived: false }),
                                  )
                                }
                              />
                            ) : (
                              <Text size="meta" tone="muted">
                                Archived
                              </Text>
                            )
                          }
                          onPress={() =>
                            navigation.navigate("SharedWorkspace", { spaceId, id: item.id })
                          }
                        />
                      );
                    })
                  : null}
              </NavGroup>
            ) : null}
          </View>
        ) : null}
        {computers.length || activeShared.length || archivedShared.length ? null : (
          <EmptyState title="Sign in to Misty on a computer to see its workspaces" />
        )}
        {computers.map((computer) => (
          <OnComputer
            key={computer.id}
            computer={computer}
            doing={doing}
            run={run}
            onOpen={(id) => navigation.navigate("Workspace", { id })}
            onAdd={() => navigation.navigate("AddWorkspace", { computerId: computer.id })}
            onTrackers={() => navigation.navigate("Trackers", { computerId: computer.id })}
            onCleanUp={() => navigation.navigate("Cleanup", { computerId: computer.id })}
          />
        ))}
        {kept.length ? (
          <View>
            <SectionHeading title="From Spaces you left" />
            {kept.map((item) => (
              <NavRow
                key={item.id}
                mark={<Icon icon={Folder} color="cream-muted" />}
                label={item.name}
                end={
                  <Text oneLine size="meta" tone="muted" className="max-w-2/5">
                    {item.leftSpace}
                  </Text>
                }
                onPress={() => navigation.navigate("Workspace", { id: item.id })}
              />
            ))}
          </View>
        ) : null}
      </ScrollView>
    </View>
  );
}

function OnComputer({
  computer,
  doing,
  run,
  onOpen,
  onAdd,
  onTrackers,
  onCleanUp,
}: {
  computer: Computer;
  doing?: string;
  run: ReturnType<typeof useDoing>["run"];
  onOpen: (id: string) => void;
  onAdd: () => void;
  onTrackers: () => void;
  onCleanUp: () => void;
}) {
  const { answer: tree, problem, reload } = useWorkspaceTree(computer);
  const space = useChats((state) => state.spaceId);
  const known = useWorkspaces().filter((item) => item.computerId === computer.id && isHere(item, space));
  const all = useStore((state) => state.workspaces);
  // The ones kept from a Space the person left have a list of their own.
  const gone =
    tree?.removed.filter((item) => !all.some((each) => each.id === item.id && each.leftSpace)) ??
    [];
  const [held, setHeld] = useState<{ id: string; repository?: ListedRepository }>();
  const [menu, setMenu] = useState(false);
  const [showsRemoved, setShowsRemoved] = useState(false);
  const [removed, setRemoved] = useState<{ id: string; name: string }>();
  const [removedMenu, setRemovedMenu] = useState(false);
  const hold = (id: string | undefined, repository?: ListedRepository) => {
    if (!id) return;
    setHeld({ id, repository });
    setMenu(true);
  };
  /** A checkout nobody worked in yet gets its workspace now. */
  const openCheckout = (checkout: string, workspace?: string) =>
    workspace
      ? onOpen(workspace)
      : void run(checkout, async () =>
          onOpen(
            (await askWorkspaces(computer.id, "workspaces.add", { checkout, space })).workspace.id,
          ),
        );
  const nothing = tree ? !tree.repositories.length && !tree.others.length : !known.length;
  const end = (id: string, text?: string) =>
    doing === id ? (
      <Spinner />
    ) : text ? (
      <Text oneLine size="meta" tone="muted" className="max-w-2/5">
        {text}
      </Text>
    ) : undefined;
  return (
    <View>
      <SectionHeading
        title={computer.name}
        end={
          computer.online ? undefined : (
            <Text size="meta" tone="muted" className="pr-4">
              Asleep or offline
            </Text>
          )
        }
      />
      {computer.online && problem ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "Try again", onPress: () => void reload() }}
          className="mx-3 mb-1"
        />
      ) : null}
      {tree
        ? tree.repositories.map((repository) => (
            <View key={repository.id}>
              <NavRow
                mark={<Icon icon={repository.git ? FolderGit2 : Folder} color="cream-muted" />}
                label={repository.name}
                hint={repository.pinned ? "pinned" : undefined}
                end={end(repository.id, repository.checkouts.find((item) => item.main)?.branch)}
                onPress={() => openCheckout(repository.id, repository.workspace)}
                onLongPress={() => hold(repository.workspace, repository)}
              />
              {repository.problem ? (
                <Text size="meta" tone="danger" className="px-13 pb-1">
                  {repository.problem}
                </Text>
              ) : null}
              {repository.checkouts
                .filter((item) => !item.main)
                .map((item) => (
                  <CheckoutRow
                    key={item.id}
                    checkout={item}
                    end={end(item.id)}
                    onPress={() => openCheckout(item.id, item.workspace)}
                    onLongPress={() => hold(item.workspace)}
                  />
                ))}
            </View>
          ))
        : known.map((item) => (
            <NavRow
              key={item.id}
              mark={<Icon icon={Folder} color="cream-muted" />}
              label={item.name}
              onPress={() => onOpen(item.id)}
            />
          ))}
      {tree?.others.map((item) => (
        <NavRow
          key={item.id}
          mark={<Icon icon={Folder} color="cream-muted" />}
          label={item.name}
          end={
            item.linked ? undefined : (
              <Text size="meta" tone="muted">
                No folder
              </Text>
            )
          }
          onPress={() => onOpen(item.id)}
          onLongPress={() => hold(item.id)}
        />
      ))}
      {nothing ? (
        computer.online ? (
          <NavRow
            mark={<Icon icon={Plus} color="cream-muted" />}
            label="Add a workspace"
            onPress={onAdd}
          />
        ) : (
          <Text size="meta" tone="muted" className="px-4">
            No workspaces yet.
          </Text>
        )
      ) : null}
      {gone.length ? (
        <NavGroup
          title={`Removed from the list (${gone.length})`}
          open={showsRemoved}
          onToggle={() => setShowsRemoved(!showsRemoved)}
        >
          {showsRemoved
            ? gone.map((item) => (
                <NavRow
                  key={item.id}
                  mark={<Icon icon={Folder} color="cream-muted" />}
                  label={item.name}
                  end={end(item.id)}
                  onPress={() => {
                    setRemoved(item);
                    setRemovedMenu(true);
                  }}
                />
              ))
            : null}
        </NavGroup>
      ) : null}
      {tree ? (
        <NavRow
          mark={<Icon icon={Ticket} color="cream-muted" />}
          label="Linear and Jira issues"
          onPress={onTrackers}
        />
      ) : null}
      {tree && !nothing ? (
        <NavRow
          mark={<Icon icon={BrushCleaning} color="cream-muted" />}
          label="Clean up workspaces"
          onPress={onCleanUp}
        />
      ) : null}
      <WorkspaceMenu
        workspace={known.find((item) => item.id === held?.id)}
        repository={held?.repository}
        open={menu}
        onClose={() => setMenu(false)}
        onProblem={(work) => void run("change", work)}
      />
      <ActionSheet
        open={removedMenu}
        onClose={() => setRemovedMenu(false)}
        label={removed?.name ?? ""}
        rows={
          removed
            ? [
                {
                  label: "Put back on the list",
                  icon: RotateCcw,
                  onPress: () =>
                    void run(removed.id, () =>
                      askWorkspaces(computer.id, "workspaces.change", {
                        workspace: removed.id,
                        change: { archived: false },
                      }),
                    ),
                },
                {
                  label: "Delete workspace",
                  icon: Trash2,
                  danger: true,
                  onPress: () =>
                    void run(removed.id, () =>
                      askWorkspaces(computer.id, "workspaces.change", {
                        workspace: removed.id,
                        change: { deleted: true },
                      }),
                    ),
                },
              ]
            : []
        }
      />
    </View>
  );
}

/** One of a repository's worktrees. */
export function CheckoutRow({
  checkout,
  flat,
  end,
  onPress,
  onLongPress,
}: {
  checkout: ListedCheckout;
  /** It isn’t under its repository. */ flat?: boolean;
  end?: ReactNode;
  onPress: () => void;
  onLongPress?: () => void;
}) {
  const gone = checkout.prunable || checkout.bare;
  return (
    <View className={flat ? undefined : "pl-6"}>
      {gone ? (
        <View accessible className="mx-2 min-h-10 flex-row items-center gap-3 px-2 py-1 opacity-55">
          <View className="w-6 items-center">
            <Icon icon={GitBranch} color="cream-muted" />
          </View>
          <Text oneLine className="min-w-0 flex-1">
            {checkout.name}
          </Text>
          <Text size="meta" tone="muted">
            {checkout.bare ? "No files" : "Its folder is gone"}
          </Text>
        </View>
      ) : (
        <NavRow
          mark={<Icon icon={GitBranch} color="cream-muted" />}
          label={checkout.name}
          end={end}
          onPress={onPress}
          onLongPress={onLongPress}
        />
      )}
    </View>
  );
}
