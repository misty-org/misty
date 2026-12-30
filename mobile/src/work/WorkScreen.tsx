import {
  transferExpiryLabel,
  type SharedWorkspaceInvite,
  type SharedWorkspaceTransfer,
} from "@misty/work/spaces/shared_workspace_access";
import {
  ActionSheet,
  Button,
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
import { Archive, Ellipsis, Eye, FilePenLine, Folder, GitPullRequest, ListFilter, Network, Plus, Square, Users } from "lucide-react-native";
import { useEffect, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { usePassing, say } from "@/notices/passing";
import { useOpened } from "@/shell/opened";
import type { PagesNavigation } from "@/shell/pages";
import { useAgents } from "@/model/agent_store";
import { me, useChats } from "@/model/chat_store";
import { useDeviceTrust } from "@/model/device_trust_store";
import { reasonOf } from "@/model/reason";
import { useSharedBuildChats } from "@/model/shared_build_chats_store";
import { useShared } from "@/model/shared_store";
import { useIsHere, useWorkspaceList, useWorkspaces } from "@/model/workspace_store";
import { isBotThread, useStore } from "@/model/store";
import { stateOf } from "@/model/turn_reading";
import { useUnsentOf } from "@/model/unsent_store";
import type { Conversation } from "@/model/types";
import { AgentRulesButton } from "@/permissions/AgentRulesButton";
import { nameTo, usePersonOf } from "@/shared/people";
import { useShallow } from "zustand/react/shallow";
import { SharedFaces } from "@/shared/SharedFaces";
import { SyncStatusBadge } from "@/shell/SyncStatusBadge";
import { phoneWord } from "@/shell/this_phone";
import { ConversationMenu, type ConversationStep } from "./ConversationMenu";
import { ConversationRow } from "./ConversationRow";
import { DraftsSheet } from "./DraftsSheet";

/** The open Space's work from every computer in one list, what needs the person first. */
export function WorkScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const opened = useOpened();
  const { conversations, computers, archived, loaded, problem: unread, loadAll, stop } = useStore(
    useShallow((state) => ({
      conversations: state.conversations,
      computers: state.computers,
      archived: state.archived,
      loaded: state.loaded,
      problem: state.problem,
      loadAll: state.loadAll,
      stop: state.stop,
    })),
  );
  const workspaces = useWorkspaces();
  const isHere = useIsHere();
  const currentConfirmation = useDeviceTrust((state) => state.currentConfirmation);
  const pendingDeviceConfirmations = useDeviceTrust(
    (state) => state.confirmations.filter((item) => item.state === "pending").length,
  );
  const { problem: unlisted, load: loadWorkspaces } = useWorkspaceList(
    useShallow((state) => ({ problem: state.problem, load: state.load })),
  );
  const [computerId, setComputerId] = useState<string>();
  const [picked, setPicked] = useState<Conversation>();
  const [step, setStep] = useState<ConversationStep>();
  const [filtering, setFiltering] = useState(false);
  const [draftsOpen, setDraftsOpen] = useState(false);
  const [problem, setProblem] = useState<string>();
  const unsent = useUnsentOf();
  const draftCount = useAgents(
    (state) => Object.values(state.drafts).filter((value) => Boolean(value?.trim())).length,
  );
  useEffect(() => {
    void useAgents.getState().syncDrafts().catch(() => undefined);
  }, []);
  const scroller = useRef<ScrollViewInstance>(null);
  const room = useTabBarRoom();
  const confirmNotice = usePassing((state) => state.waiting.some((item) => item.id === "confirm-device"));
  const open = (id: string) => navigation.navigate("Conversation", { id });

  const spaceId = useChats((state) => state.spaceId);
  const shared = useShared((state) => state.bySpace[spaceId]);
  const incomingInvites = useShared((state) => state.incomingInvites);
  const spaceTransfers = useShared((state) => state.transfersBySpace[spaceId]);
  const sharedWithMe = useSharedBuildChats((state) => state.sharedWithMe);
  const personOf = usePersonOf();
  const [respondingId, setRespondingId] = useState<string>();
  const {
    load: loadShared,
    loadIncomingInvites,
    respondWorkspaceInvite,
    loadSpaceTransfers,
    respondTransfer,
  } = useShared.getState();
  const { loadList: loadSharedWithMe } = useSharedBuildChats.getState();
  useEffect(() => {
    if (spaceId) {
      void loadShared(spaceId);
      void loadSpaceTransfers(spaceId);
    }
  }, [loadShared, loadSpaceTransfers, spaceId]);
  useEffect(() => {
    void loadSharedWithMe();
    void loadIncomingInvites();
  }, [loadIncomingInvites, loadSharedWithMe]);
  useEffect(() => {
    if (returns) scroller.current?.scrollTo({ y: 0 });
  }, [returns]);

  // One person's computer says nothing about a workspace of several.
  const together = computerId ? [] : (shared ?? []).filter((item) => !item.archived_at);
  const pendingInvites = computerId
    ? []
    : incomingInvites.filter((item) => item.status === "pending");
  const pendingTransfers = computerId
    ? []
    : (spaceTransfers ?? []).filter((item) => item.status === "pending" && item.can_accept);
  const nowMs = Date.now();
  const answerInvite = async (invite: SharedWorkspaceInvite, action: "accept" | "decline") => {
    if (respondingId) return;
    setRespondingId(invite.id);
    try {
      await respondWorkspaceInvite(invite, action);
      say({
        id: `shared-invite-${action}-${invite.id}`,
        message:
          action === "accept"
            ? `Joined “${invite.workspace_name || "shared workspace"}”`
            : "Workspace invitation declined",
      });
      if (action === "accept") {
        useChats.getState().openSpace(invite.space_id);
        navigation.navigate("SharedWorkspace", { spaceId: invite.space_id, id: invite.workspace_id });
      }
    } catch (reason) {
      setProblem(reasonOf(reason));
    } finally {
      setRespondingId(undefined);
    }
  };
  const answerTransfer = async (transfer: SharedWorkspaceTransfer, action: "accept" | "decline") => {
    if (respondingId) return;
    setRespondingId(transfer.id);
    try {
      await respondTransfer(transfer.space_id, transfer.id, action);
      say({
        id: `shared-transfer-${action}-${transfer.id}`,
        message:
          action === "accept"
            ? `Ownership of “${transfer.workspace_name || "shared workspace"}” transferred`
            : "Transfer request declined",
      });
    } catch (reason) {
      setProblem(reasonOf(reason));
    } finally {
      setRespondingId(undefined);
    }
  };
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
              <SyncStatusBadge hideWhenSynced />
              <AgentRulesButton page="my_work" />
              <IconButton label="Activity map" icon={Network} onPress={() => navigation.navigate("AgentActivityMap")} />
              <IconButton label="Drafts" icon={FilePenLine} active={draftCount > 0 || unsent.length > 0} onPress={() => setDraftsOpen(true)} />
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
        {problem ? <Notice tone="error" message={problem} action={{ label: "Dismiss", onPress: () => setProblem(undefined) }} className="mx-4 my-2" /> : null}
        {unread ? <Notice tone="error" message={unread} action={{ label: "Try again", onPress: () => void loadAll() }} className="mx-4 my-2" /> : null}
        {list(now)}
        {!computerId && sharedWithMe.length ? (
          <View>
            <SectionHeading title="Shared with me" count={sharedWithMe.length} />
            {sharedWithMe.map((item) => (
              <NavRow
                key={item.session_id}
                mark={<Icon icon={Eye} color="cream-muted" />}
                label={item.title}
                hint={`${item.owner_name} · ${item.space_name}`}
                end={<Text size="meta" tone="muted">{item.handed ? "Handed to you" : item.level === "work" ? "Can work" : "View only"}</Text>}
                active={opened.is("SharedBuildChat", { sessionId: item.session_id })}
                onPress={() => navigation.navigate("SharedBuildChat", { sessionId: item.session_id })}
              />
            ))}
          </View>
        ) : null}
        {pendingInvites.length ? (
          <View className="gap-2 pb-1">
            <SectionHeading title="Workspace invitations" count={pendingInvites.length} />
            {pendingInvites.map((invite) => (
              <View key={invite.id} className="mx-3 gap-2 rounded-xl bg-row-hover px-3.5 py-3">
                <View className="gap-0.5">
                  <Text tone="bright" weight="medium">
                    {`${invite.inviter_name || "Someone"} invited you to ${invite.workspace_name || "a shared workspace"}${invite.space_name ? ` in ${invite.space_name}` : ""}`}
                  </Text>
                  <Text size="meta" tone="muted">
                    {transferExpiryLabel(invite.expires_at, nowMs)}
                  </Text>
                </View>
                <View className="flex-row gap-2">
                  <Button
                    label="Decline"
                    variant="quiet"
                    disabled={Boolean(respondingId)}
                    onPress={() => void answerInvite(invite, "decline")}
                  />
                  <Button
                    label="Accept"
                    variant="primary"
                    busy={respondingId === invite.id}
                    disabled={Boolean(respondingId)}
                    onPress={() => void answerInvite(invite, "accept")}
                  />
                </View>
              </View>
            ))}
          </View>
        ) : null}
        {pendingTransfers.length ? (
          <View className="gap-2 pb-1">
            <SectionHeading title="Pending transfers" count={pendingTransfers.length} />
            {pendingTransfers.map((transfer) => {
              const fromKnown = nameTo(personOf(transfer.from_user_id));
              const fromName =
                transfer.from_user_id === me
                  ? "You"
                  : fromKnown !== "Someone"
                    ? fromKnown
                    : transfer.from_username || "Someone";
              const target = transfer.to_team_id
                ? transfer.to_team_name || "your team"
                : "you";
              return (
                <View key={transfer.id} className="mx-3 gap-2 rounded-xl bg-row-hover px-3.5 py-3">
                  <View className="gap-0.5">
                    <Text tone="bright" weight="medium">
                      {`${fromName} asked ${target} to take over “${transfer.workspace_name || "shared workspace"}”`}
                    </Text>
                    <Text size="meta" tone="muted">
                      {transferExpiryLabel(transfer.expires_at, nowMs)}
                    </Text>
                    {transfer.message ? <Text size="meta">{transfer.message}</Text> : null}
                  </View>
                  <View className="flex-row flex-wrap gap-2">
                    <Button
                      label="Decline"
                      variant="quiet"
                      disabled={Boolean(respondingId)}
                      onPress={() => void answerTransfer(transfer, "decline")}
                    />
                    <Button
                      label="Accept"
                      variant="primary"
                      busy={respondingId === transfer.id}
                      disabled={Boolean(respondingId)}
                      onPress={() => void answerTransfer(transfer, "accept")}
                    />
                    <Button
                      label="View"
                      variant="secondary"
                      disabled={Boolean(respondingId)}
                      onPress={() =>
                        navigation.navigate("SharedWorkspace", {
                          spaceId: transfer.space_id,
                          id: transfer.workspace_id,
                        })
                      }
                    />
                  </View>
                </View>
              );
            })}
          </View>
        ) : null}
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
          {computers.length ? <NavRow mark={<Icon icon={Network} color="cream-muted" />} label="Swarms" active={opened.is("Swarms")} onPress={() => navigation.navigate("Swarms")} /> : null}
        </View>
        {list(before)}
        {archived.some(isHere) ? <NavRow mark={<Icon icon={Archive} color="cream-muted" />} label="Archived conversations" active={opened.is("Archived")} onPress={() => navigation.navigate("Archived")} /> : null}
        {shown.length || together.length || sharedWithMe.length || pendingInvites.length || pendingTransfers.length || !loaded ? null : (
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
      <DraftsSheet
        open={draftsOpen}
        onClose={() => setDraftsOpen(false)}
        onOpenConversation={open}
        onOpenShared={(targetSpace, id) => navigation.navigate("SharedWorkspace", { spaceId: targetSpace, id })}
        onOpenNew={onNew}
      />
    </>
  );
}
