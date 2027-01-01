import { botSummary } from "@misty/agent-kit/bots/botConversations";
import { ActionSheet, EmptyState, Icon, IconButton, NavRow, Notice, PageTitle, SectionHeading, SwipeRow, Text, useTabBarRoom } from "@misty-ui/mobile";
import { useNavigation } from "@react-navigation/native";
import { Archive, Ellipsis, Eye, FilePenLine, Folder, GitPullRequest, ListFilter, Network, Plus, SlidersHorizontal, Square, Users } from "lucide-react-native";
import { useEffect, useRef, useState } from "react";
import { ScrollView, View, type ScrollViewInstance } from "react-native";
import { useShallow } from "zustand/react/shallow";
import { BotRow } from "@/features/bots/BotRow";
import { useAgents } from "@/state/agentStore";
import { useBots } from "@/state/botStore";
import { useChats } from "@/state/chatStore";
import { useSharedBuildChats } from "@/state/sharedBuildChatsStore";
import { useShared } from "@/state/sharedStore";
import { isBotThread, useStore } from "@/state/store";
import { stateOf } from "@/state/turnReading";
import type { Conversation } from "@/state/types";
import { useUnsentOf } from "@/state/unsentStore";
import { useShownConversations, useWorkspaceList, useWorkspaces } from "@/state/workspaceStore";
import { AgentRulesButton } from "@/features/account/permissions/AgentRulesButton";
import { SharedFaces } from "@/shared/SharedFaces";
import { useOpened } from "@/app/shell/opened";
import type { PagesNavigation } from "@/app/shell/pages";
import { SyncStatusBadge } from "@/app/shell/SyncStatusBadge";
import { ConversationMenu, type ConversationStep } from "./ConversationMenu";
import { ConversationRow } from "./ConversationRow";
import { DraftsSheet } from "./DraftsSheet";

/** Build: the person's threads from every computer and every Space, what needs them first, with their projects and their Bots. */
export function WorkScreen({ returns, onNew }: { returns: number; onNew: () => void }) {
  const navigation = useNavigation<PagesNavigation>();
  const opened = useOpened();
  const { computers, archived, loaded, problem: unread, loadAll, stop } = useStore(
    useShallow((state) => ({
      computers: state.computers,
      archived: state.archived,
      loaded: state.loaded,
      problem: state.problem,
      loadAll: state.loadAll,
      stop: state.stop,
    })),
  );
  const conversations = useShownConversations();
  const workspaces = useWorkspaces();
  const { bots, talks, unreadBots, loadBots } = useBots(
    useShallow((state) => ({ bots: state.bots, talks: state.conversations, unreadBots: state.problem, loadBots: state.load })),
  );
  const { problem: unlisted, load: loadWorkspaces } = useWorkspaceList(useShallow((state) => ({ problem: state.problem, load: state.load })));
  const [computerId, setComputerId] = useState<string>();
  const [picked, setPicked] = useState<Conversation>();
  const [step, setStep] = useState<ConversationStep>();
  const [filtering, setFiltering] = useState(false);
  const [draftsOpen, setDraftsOpen] = useState(false);
  const [problem, setProblem] = useState<string>();
  const unsent = useUnsentOf();
  const draftCount = useAgents((state) => Object.values(state.drafts).filter((value) => Boolean(value?.trim())).length);
  useEffect(() => {
    void useAgents.getState().syncDrafts().catch(() => undefined);
  }, []);
  const scroller = useRef<ScrollViewInstance>(null);
  const room = useTabBarRoom();
  const open = (id: string) => navigation.navigate("Conversation", { id });

  const spaceId = useChats((state) => state.spaceId);
  const shared = useShared((state) => state.bySpace[spaceId]);
  const sharedWithMe = useSharedBuildChats((state) => state.sharedWithMe);
  useEffect(() => {
    if (spaceId) void useShared.getState().load(spaceId);
  }, [spaceId]);
  useEffect(() => {
    void useSharedBuildChats.getState().loadList();
  }, []);
  useEffect(() => {
    if (returns) scroller.current?.scrollTo({ y: 0 });
  }, [returns]);

  // One person's computer says nothing about a workspace of several.
  const together = computerId ? [] : (shared ?? []).filter((item) => !item.archived_at);
  const shown = conversations.filter((item) => !isBotThread(item) && (!computerId || item.device_id === computerId));
  const shownWorkspaces = workspaces.filter((item) => !computerId || item.computerId === computerId);
  // The one that was heard from last is on top, as in any list of chats.
  const team = computerId
    ? []
    : bots.map((bot) => ({ bot, at: botSummary(talks, bot.id).chat?.last_at ?? "" })).sort((a, b) => b.at.localeCompare(a.at));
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
                ...(stateOf(item) === "working"
                  ? [
                      {
                        label: "Stop",
                        icon: Square,
                        danger: true,
                        onPress: () =>
                          void stop(item.id).catch((reason: Error) => setProblem(reason.message)),
                      },
                    ]
                  : []),
                { label: "Archive", icon: Archive, onPress: () => pick(item, "archive") },
                { label: "More", icon: Ellipsis, onPress: () => pick(item, "menu") },
              ]}
            >
              {(rowActions) => (
                <ConversationRow
                  {...rowActions}
                  conversation={item}
                  active={opened.is("Conversation", { id: item.id })}
                  onPress={() => open(item.id)}
                />
              )}
            </SwipeRow>
          ))}
        </View>
      ) : null,
    );
  return (
    <>
      <ScrollView ref={scroller} contentContainerStyle={{ paddingBottom: room, flexGrow: 1 }} className="flex-1">
        <PageTitle
          title="Build"
          actions={
            <>
              <AgentRulesButton page="my_work" />
              <IconButton label="Activity map" icon={Network} onPress={() => navigation.navigate("AgentActivityMap")} />
              <IconButton label="Drafts" icon={FilePenLine} active={draftCount > 0 || unsent.length > 0} onPress={() => setDraftsOpen(true)} />
              <IconButton label="Filter by computer" icon={ListFilter} active={Boolean(computerId)} onPress={() => setFiltering(true)} />
            </>
          }
        />
        <View className="flex-row px-4"><SyncStatusBadge hideWhenSynced /></View>
        {problem ? (
          <Notice
            tone="error"
            message={problem}
            action={{ label: "Dismiss", onPress: () => setProblem(undefined) }}
            className="mx-4 my-2"
          />
        ) : null}
        {unread ? (
          <Notice
            tone="error"
            message={unread}
            action={{ label: "Try again", onPress: () => void loadAll() }}
            className="mx-4 my-2"
          />
        ) : null}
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
                end={
                  <Text size="meta" tone="muted">
                    {item.handed
                      ? "Handed to you"
                      : item.level === "work"
                        ? "Can work"
                        : "View only"}
                  </Text>
                }
                active={opened.is("SharedBuildChat", { sessionId: item.session_id })}
                onPress={() =>
                  navigation.navigate("SharedBuildChat", { sessionId: item.session_id })
                }
              />
            ))}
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
                end={
                  item.state === "stopped" ? (
                    <Text size="meta" tone="waiting">
                      Stopped
                    </Text>
                  ) : (
                    <SharedFaces workspace={item} />
                  )
                }
                active={opened.is("SharedWorkspace", { id: item.id })}
                onPress={() => navigation.navigate("SharedWorkspace", { spaceId, id: item.id })}
              />
            ))}
          </View>
        ) : null}
        <View>
          <SectionHeading
            title="Projects"
            end={
              <IconButton
                label="Add a project"
                icon={Plus}
                onPress={() => navigation.navigate("AddWorkspace", { computerId })}
              />
            }
          />
          {unlisted ? (
            <Notice
              tone="error"
              message={unlisted}
              action={{ label: "Try again", onPress: () => void loadWorkspaces() }}
              className="mx-4 my-2"
            />
          ) : null}
          {shownWorkspaces.slice(0, 5).map((item) => (
            <NavRow
              key={item.id}
              mark={<Icon icon={Folder} color="cream-muted" />}
              label={item.name}
              end={
                <Text oneLine size="meta" tone="muted" className="max-w-2/5">
                  {computers.find((each) => each.id === item.computerId)?.name}
                </Text>
              }
              active={opened.is("Workspace", { id: item.id })}
              onPress={() => navigation.navigate("Workspace", { id: item.id })}
            />
          ))}
          <NavRow
            mark={<Icon icon={Ellipsis} color="cream-muted" />}
            label="All projects"
            active={opened.is("Workspaces")}
            onPress={() => navigation.navigate("Workspaces")}
          />
          {computers.length ? (
            <NavRow
              mark={<Icon icon={GitPullRequest} color="cream-muted" />}
              label="Pull requests and issues"
              active={opened.is("Inbox")}
              onPress={() => navigation.navigate("Inbox")}
            />
          ) : null}
          {computers.length ? (
            <NavRow
              mark={<Icon icon={Network} color="cream-muted" />}
              label="Swarms"
              active={opened.is("Swarms")}
              onPress={() => navigation.navigate("Swarms")}
            />
          ) : null}
        </View>
        {computerId ? null : (
          <View>
            <SectionHeading
              title="Bots"
              end={
                <View className="flex-row">
                  <AgentRulesButton page="bots" />
                  <IconButton label="Bot groups" icon={Users} onPress={() => navigation.navigate("BotGroups")} />
                  <IconButton label="New Bot" icon={Plus} onPress={() => navigation.navigate("NewBot")} />
                </View>
              }
            />
            {unreadBots ? <Notice tone="error" message={unreadBots} action={{ label: "Try again", onPress: () => void loadBots() }} className="mx-4 my-2" /> : null}
            {team.map(({ bot }) => (
              <SwipeRow key={bot.id} actions={[{ label: "Settings", icon: SlidersHorizontal, onPress: () => navigation.navigate("Bot", { id: bot.id }) }]}>
                {(rowActions) => (
                  <View className="bg-charcoal-bg">
                    <BotRow
                      {...rowActions}
                      bot={bot}
                      active={opened.is("Conversation", { id: bot.thread_id })}
                      onPress={() => open(bot.thread_id)}
                      onLongPress={() => navigation.navigate("Bot", { id: bot.id })}
                    />
                  </View>
                )}
              </SwipeRow>
            ))}
          </View>
        )}
        {list(before)}
        {archived.length ? (
          <NavRow
            mark={<Icon icon={Archive} color="cream-muted" />}
            label="Archived conversations"
            active={opened.is("Archived")}
            onPress={() => navigation.navigate("Archived")}
          />
        ) : null}
        {shown.length ||
        together.length ||
        sharedWithMe.length ||
        team.length ||
        !loaded ? null : (
          <EmptyState
            title="No conversations yet"
            action={{ label: "New conversation", onPress: onNew }}
          />
        )}
      </ScrollView>
      {picked ? <ConversationMenu conversation={picked} step={step} onStep={setStep} /> : null}
      <ActionSheet
        open={filtering}
        onClose={() => setFiltering(false)}
        label="Filter by computer"
        rows={[
          {
            label: "All computers",
            selected: !computerId,
            onPress: () => setComputerId(undefined),
          },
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
        onOpenShared={(targetSpace, id) =>
          navigation.navigate("SharedWorkspace", { spaceId: targetSpace, id })
        }
        onOpenNew={onNew}
      />
    </>
  );
}
