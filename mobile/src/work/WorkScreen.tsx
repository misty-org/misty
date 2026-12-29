import {
  ActionSheet,
  EmptyState,
  Icon,
  IconButton,
  NavRow,
  Notice,
  PageTitle,
  SectionHeading,
  SwipeRow,
  Text,
  useTabBarRoom,
} from "@misty/ui-native";
import { useNavigation } from "@react-navigation/native";
import { Archive, Ellipsis, Folder, GitPullRequest, ListFilter, Plus, Square, Users } from "lucide-react-native";
import { useEffect, useMemo, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { usePassing } from "@/notices/passing";
import { useOpened } from "@/shell/opened";
import type { PagesNavigation } from "@/shell/pages";
import { useChats } from "@/model/chat_store";
import { useDeviceTrust } from "@/model/device_trust_store";
import { useShared } from "@/model/shared_store";
import { useIsHere, useWorkspaceList, useWorkspaces } from "@/model/workspace_store";
import { isBotThread, useStore } from "@/model/store";
import { stateOf } from "@/model/turn_reading";
import type { Conversation } from "@/model/types";
import { AgentRulesButton } from "@/permissions/AgentRulesButton";
import { SharedFaces } from "@/shared/SharedFaces";
import { phoneWord } from "@/shell/this_phone";
import { withoutSpace, useMoveWorkspacesPrompt } from "@/workspaces/move_workspaces";
import { MoveWorkspacesSheet } from "@/workspaces/MoveWorkspacesSheet";
import { ConversationMenu, type ConversationStep } from "./ConversationMenu";
import { ConversationRow } from "./ConversationRow";

/** The open Space's work from every computer in one list, what needs the person first. */
export function WorkScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const opened = useOpened();
  const { conversations, computers, archived, loaded, problem: unread, loadAll, stop } = useStore();
  const workspaces = useWorkspaces();
  const isHere = useIsHere();
  const currentConfirmation = useDeviceTrust((state) => state.currentConfirmation);
  const pendingDeviceConfirmations = useDeviceTrust(
    (state) => state.confirmations.filter((item) => item.state === "pending").length,
  );
  const { items: syncedWorkspaces, problem: unlisted, load: loadWorkspaces } = useWorkspaceList();
  const moveAsked = useMoveWorkspacesPrompt((state) => state.asked);
  const spacesCount = useChats((state) => state.spaces.length);
  const unspacedCount = useMemo(() => withoutSpace(syncedWorkspaces).length, [syncedWorkspaces]);
  const [computerId, setComputerId] = useState<string>();
  const [picked, setPicked] = useState<Conversation>();
  const [step, setStep] = useState<ConversationStep>();
  const [filtering, setFiltering] = useState(false);
  const [problem, setProblem] = useState<string>();
  const scroller = useRef<ScrollViewInstance>(null);
  const room = useTabBarRoom();
  const confirmNotice = usePassing((state) => state.waiting.some((item) => item.id === "confirm-device"));
  const open = (id: string) => navigation.navigate("Conversation", { id });

  const spaceId = useChats((state) => state.spaceId);
  const shared = useShared((state) => state.bySpace[spaceId]);
  const { load: loadShared } = useShared.getState();
  useEffect(() => {
    if (spaceId) void loadShared(spaceId);
  }, [loadShared, spaceId]);
  useEffect(() => {
    if (returns) scroller.current?.scrollTo({ y: 0 });
  }, [returns]);

  // One person's computer says nothing about a workspace of several.
  const together = computerId ? [] : (shared ?? []).filter((item) => !item.archived_at);
  const shown = conversations.filter((item) => !isBotThread(item) && isHere(item) && (!computerId || item.device_id === computerId));
  const shownWorkspaces = workspaces.filter((item) => !computerId || item.computerId === computerId);
  const now: [string, Conversation[]][] = [
    ["Needs you", shown.filter((item) => stateOf(item) === "waiting")],
    ["Working", shown.filter((item) => stateOf(item) === "working")],
  ];
  const before: typeof now = [
    ["Recent", shown.filter((item) => stateOf(item) !== "waiting" && stateOf(item) !== "working")],
  ];
  const pick = (item: Conversation, to: ConversationStep) => {
    setPicked(item);
    setStep(to);
  };
  const list = (groups: typeof now) =>
    groups.map(([title, items]) =>
      items.length ? (
        <View key={title}>
          <SectionHeading title={title} />
          {items.map((item) => (
            <SwipeRow
              key={item.id}
              actions={[
                ...(stateOf(item) === "working" ? [{ label: "Stop", icon: Square, danger: true, onPress: () => void stop(item.id).catch((reason: Error) => setProblem(reason.message)) }] : []),
                { label: "Archive", icon: Archive, onPress: () => pick(item, "archive") },
                { label: "More", icon: Ellipsis, onPress: () => pick(item, "menu") },
              ]}
            >
              {(rowActions) => <ConversationRow {...rowActions} conversation={item} active={opened.is("Conversation", { id: item.id })} onPress={() => open(item.id)} />}
            </SwipeRow>
          ))}
        </View>
      ) : null,
    );
  return (
    <>
      <ScrollView ref={scroller} contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }} className="flex-1">
        <PageTitle
          title="Work"
          actions={
            <>
              <AgentRulesButton page="my_work" />
              <IconButton label="Filter by computer" icon={ListFilter} active={Boolean(computerId)} onPress={() => setFiltering(true)} />
            </>
          }
        />
        {currentConfirmation && !currentConfirmation.confirmed ? (
          <Notice
            message={
              currentConfirmation.shortCode
                ? `This ${phoneWord} isn't confirmed yet. Code: ${currentConfirmation.shortCode}`
                : `This ${phoneWord} needs confirmation from a trusted device before signing Bot cards.`
            }
            action={{ label: "Confirm", onPress: () => navigation.navigate("DeviceTrust") }}
            className="mx-4 my-2"
          />
        ) : pendingDeviceConfirmations > 0 && !confirmNotice ? (
          <Notice
            message={`${pendingDeviceConfirmations} new ${pendingDeviceConfirmations === 1 ? "device is" : "devices are"} waiting for your confirmation.`}
            action={{ label: "Review", onPress: () => navigation.navigate("DeviceTrust") }}
            className="mx-4 my-2"
          />
        ) : null}
        {unspacedCount > 0 && moveAsked && spacesCount > 0 ? (
          <Notice
            message={`${unspacedCount} ${unspacedCount === 1 ? "workspace isn’t" : "workspaces aren’t"} in a Space yet.`}
            action={{ label: "Move", onPress: () => useMoveWorkspacesPrompt.getState().reopen() }}
            className="mx-4 my-2"
          />
        ) : null}
        {problem ? <Notice tone="error" message={problem} action={{ label: "Dismiss", onPress: () => setProblem(undefined) }} className="mx-4 my-2" /> : null}
        {unread ? <Notice tone="error" message={unread} action={{ label: "Try again", onPress: () => void loadAll() }} className="mx-4 my-2" /> : null}
        {list(now)}
        {together.length ? (
          <View>
            <SectionHeading title="Shared" />
            {together.map((item) => (
              <NavRow
                key={item.id}
                mark={<Icon icon={Users} color="cream-muted" />}
                label={item.name}
                hint={item.state === "stopped" ? "Stopped" : undefined}
                end={item.state === "stopped" ? <Text size="meta" tone="waiting">Stopped</Text> : <SharedFaces workspace={item} />}
                active={opened.is("SharedWorkspace", { id: item.id })}
                onPress={() => navigation.navigate("SharedWorkspace", { spaceId, id: item.id })}
              />
            ))}
          </View>
        ) : null}
        <View>
          <SectionHeading title="Workspaces" end={<IconButton label="Add a workspace" icon={Plus} onPress={() => navigation.navigate("AddWorkspace", { computerId })} />} />
          {unlisted ? <Notice tone="error" message={unlisted} action={{ label: "Try again", onPress: () => void loadWorkspaces() }} className="mx-4 my-2" /> : null}
          {shownWorkspaces.slice(0, 3).map((item) => (
            <NavRow
              key={item.id}
              mark={<Icon icon={Folder} color="cream-muted" />}
              label={item.name}
              end={<Text oneLine size="meta" tone="muted" className="max-w-2/5">{computers.find((each) => each.id === item.computerId)?.name}</Text>}
              active={opened.is("Workspace", { id: item.id })}
              onPress={() => navigation.navigate("Workspace", { id: item.id })}
            />
          ))}
          <NavRow mark={<Icon icon={Ellipsis} color="cream-muted" />} label="All workspaces" active={opened.is("Workspaces")} onPress={() => navigation.navigate("Workspaces")} />
          {computers.length ? <NavRow mark={<Icon icon={GitPullRequest} color="cream-muted" />} label="Pull requests and issues" active={opened.is("Inbox")} onPress={() => navigation.navigate("Inbox")} /> : null}
        </View>
        {list(before)}
        {archived.some(isHere) ? <NavRow mark={<Icon icon={Archive} color="cream-muted" />} label="Archived conversations" active={opened.is("Archived")} onPress={() => navigation.navigate("Archived")} /> : null}
        {shown.length || together.length || !loaded ? null : (
          <EmptyState title="No work here yet" action={{ label: "New conversation", onPress: onNew }} />
        )}
      </ScrollView>
      {picked ? <ConversationMenu conversation={picked} step={step} onStep={setStep} /> : null}
      <ActionSheet
        open={filtering}
        onClose={() => setFiltering(false)}
        label="Filter by computer"
        rows={[
          { label: "All computers", selected: !computerId, onPress: () => setComputerId(undefined) },
          ...computers.map((item) => ({
            label: item.name,
            detail: item.online ? undefined : "Offline",
            selected: item.id === computerId,
            onPress: () => setComputerId(item.id),
          })),
        ]}
      />
      <MoveWorkspacesSheet />
    </>
  );
}
