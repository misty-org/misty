import { spaceCan } from "@misty/live/spaces/spaceRights";
import {
  createSharedWorkspaceAccessApi,
  type SharedWorkspaceTransfer,
} from "@misty/live/spaces/sharedWorkspaceAccess";
import {
  memberOf,
  type SharedChat,
  type SharedWorkspace,
} from "@misty/live/spaces/sharedWorkspaces";
import {
  ActionSheet,
  afterSheet,
  Button,
  ConfirmSheet,
  EmptyState,
  GroupRow,
  IconButton,
  Notice,
  PageHeader,
  PaneLoading,
  RowGroup,
  SectionHeading,
  SwitchRow,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import {
  Archive,
  ArchiveRestore,
  ArrowRightLeft,
  Ellipsis,
  LogOut,
  MessageSquare,
  Pencil,
  Users,
} from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { Face } from "@/features/spaces/chats/Face";
import { shortTime } from "@/features/spaces/chats/time";
import { me } from "@/state/chatStore";
import { ownerServer } from "@/state/ownerServer";
import { reasonOf } from "@/state/reason";
import { useShared } from "@/state/sharedStore";
import { useSpace } from "@/state/spaceStore";
import { say } from "@/features/settings/notices/passing";
import { AgentRulesButton } from "@/features/account/permissions/AgentRulesButton";
import { NameSheet } from "@/app/shell/NameSheet";
import type { Pages, PagesNavigation } from "@/app/shell/pages";
import { Joining } from "./Joining";
import { nameTo, useJoined, usePersonOf } from "./people";
import { SharedAccessSheet } from "./SharedAccessSheet";
import { SharedQueue } from "./SharedQueue";
import { SharedTransferBanner } from "./SharedTransferBanner";
import { SharedTransferSheet } from "./SharedTransferSheet";
import { Stopped } from "./Stopped";
import { useSharedWorkspace } from "./useShared";

const accessApi = createSharedWorkspaceAccessApi(ownerServer);

/** A workspace several people of a Space work in, one message at a time, each on their own computer. */
export function SharedWorkspaceScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "SharedWorkspace">) {
  const { spaceId, id } = route.params;
  const { workspace, loaded, problem } = useSharedWorkspace(spaceId, id);
  if (workspace) return <Opened workspace={workspace} problem={problem} navigation={navigation} />;
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader title="Shared workspace" onBack={navigation.goBack} />
      {loaded ? (
        <EmptyState
          title="This workspace isn’t available"
          line="It was removed, or you aren’t in its Space anymore."
        />
      ) : (
        <PaneLoading
          label="Opening the workspace"
          problem={problem}
          onRetry={() => void useShared.getState().load(spaceId)}
        />
      )}
    </View>
  );
}

const noChats: SharedChat[] = [];

function Opened({
  workspace,
  problem,
  navigation,
}: {
  workspace: SharedWorkspace;
  problem?: string;
  navigation: PagesNavigation;
}) {
  const { id, space_id: spaceId, name } = workspace;
  const { bottom } = useSafeAreaInsets();
  const chats = useShared((state) => state.chats[id]) ?? noChats;
  const space = useSpace(spaceId)?.space;
  const personOf = usePersonOf();
  const joined = useJoined(workspace);
  const [step, setStep] = useState<"menu" | "rename" | "leave" | "access" | "transfer">();
  const close = () => setStep(undefined);
  const mine = memberOf(workspace, me);
  const archived = Boolean(workspace.archived_at);
  const manages = workspace.created_by === me || Boolean(space && spaceCan(space, "space.rename"));
  const { change, leave, loadChats, setQuestionSharing } = useShared.getState();
  const [transfers, setTransfers] = useState<SharedWorkspaceTransfer[]>([]);
  const reloadTransfers = useCallback(() => {
    void accessApi
      .listWorkspaceTransfers(spaceId, id)
      .then(setTransfers)
      .catch(() => undefined);
  }, [id, spaceId]);
  useEffect(() => {
    reloadTransfers();
  }, [reloadTransfers, workspace.created_by, workspace.owner_team_id]);
  const pendingTransfer = transfers.find((item) => item.status === "pending");
  const [savingQuestions, setSavingQuestions] = useState(false);
  const toggleQuestionSharing = async (allow: boolean, withUndo = true) => {
    if (savingQuestions) return;
    setSavingQuestions(true);
    const notice = `shared-questions:${id}`;
    try {
      const updated = await setQuestionSharing(workspace, allow);
      if (withUndo) {
        say({
          id: notice,
          message: allow
            ? "Teammates can now answer plain questions from your agent"
            : "Only you can answer questions from your agent",
          action: {
            label: "Undo",
            onPress: () =>
              void setQuestionSharing(updated, !allow).catch((reason: unknown) =>
                say({ id: notice, tone: "error", message: reasonOf(reason) }),
              ),
          },
        });
      }
    } catch (reason) {
      say({ id: notice, tone: "error", message: reasonOf(reason) });
    } finally {
      setSavingQuestions(false);
    }
  };
  const openChat = (chatId?: string) =>
    navigation.navigate("SharedChat", { spaceId, workspaceId: id, id: chatId });
  const archive = async (away: boolean) => {
    const notice = `shared:${id}`;
    try {
      await change(workspace, { archived: away });
      say({
        id: notice,
        message: `${away ? "Archived" : "Restored"} “${name}”`,
        action: {
          label: "Undo",
          onPress: () =>
            void change(workspace, { archived: !away }).catch((reason: unknown) =>
              say({ id: notice, tone: "error", message: reasonOf(reason) }),
            ),
        },
      });
    } catch (reason) {
      say({ id: notice, tone: "error", message: reasonOf(reason) });
    }
  };
  const rows = [
    ...(!archived
      ? [{ label: "Access", icon: Users, onPress: () => afterSheet(() => setStep("access")) }]
      : []),
    ...(pendingTransfer && (pendingTransfer.can_accept || pendingTransfer.can_cancel || manages)
      ? [
          {
            label: "Pending transfer",
            icon: ArrowRightLeft,
            onPress: () => afterSheet(() => setStep("transfer")),
          },
        ]
      : manages && !archived
        ? [
            {
              label: "Transfer ownership",
              icon: ArrowRightLeft,
              onPress: () => afterSheet(() => setStep("transfer")),
            },
          ]
        : []),
    ...(manages && !archived
      ? [{ label: "Rename", icon: Pencil, onPress: () => afterSheet(() => setStep("rename")) }]
      : []),
    ...(manages
      ? [
          archived
            ? { label: "Restore", icon: ArchiveRestore, onPress: () => void archive(false) }
            : { label: "Archive", icon: Archive, onPress: () => void archive(true) },
        ]
      : []),
    ...(mine
      ? [
          {
            label: "Leave",
            icon: LogOut,
            danger: true,
            onPress: () => afterSheet(() => setStep("leave")),
          },
        ]
      : []),
  ];
  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={name}
        line={[space?.name, workspace.branch].filter(Boolean).join(" · ")}
        onBack={navigation.goBack}
        actions={
          <>
            <AgentRulesButton page="work" />
            {rows.length ? (
              <IconButton
                label="Workspace actions"
                icon={Ellipsis}
                onPress={() => setStep("menu")}
              />
            ) : null}
          </>
        }
      />
      <ScrollView
        className="flex-1"
        contentContainerClassName="w-full max-w-3xl self-center gap-5 pt-3"
        contentContainerStyle={{ paddingBottom: bottom + 24 }}
      >
        {problem ? (
          <Notice
            tone="error"
            message={problem}
            action={{ label: "Try again", onPress: () => void loadChats(spaceId, id) }}
            className="mx-3"
          />
        ) : null}
        {archived ? (
          <Notice message="This workspace is archived. You can still read it." className="mx-3" />
        ) : null}
        <Stopped workspace={workspace} />
        {pendingTransfer ? (
          <SharedTransferBanner
            workspace={workspace}
            transfer={pendingTransfer}
            onReview={() => setStep("transfer")}
            onChanged={reloadTransfers}
          />
        ) : null}
        <SharedQueue workspace={workspace} onShowChat={openChat} />
        {mine?.ready || archived ? null : <Joining workspace={workspace} />}
        <View className="gap-1">
          <SectionHeading title="Chats" count={chats.length || undefined} />
          {chats.length ? (
            <RowGroup>
              {chats.map((chat) => (
                <GroupRow
                  key={chat.id}
                  icon={MessageSquare}
                  label={chat.title || "New chat"}
                  line={`${nameTo(personOf(chat.created_by))}, ${shortTime(Date.parse(chat.created_at))}`}
                  onPress={() => openChat(chat.id)}
                />
              ))}
            </RowGroup>
          ) : (
            <Text size="meta" tone="muted" className="px-4">
              Nobody has written here yet.
            </Text>
          )}
          {mine?.ready && !archived ? (
            <Button
              size="lg"
              variant="primary"
              label="New chat"
              className="mx-3 mt-2"
              onPress={() => openChat()}
            />
          ) : null}
        </View>
        {joined.length ? (
          <View className="gap-1">
            <SectionHeading title="People" count={joined.length} />
            <RowGroup>
              {joined.map((person) => {
                const member = memberOf(workspace, person.id);
                const here = workspace.online.includes(person.id);
                return (
                  <GroupRow
                    key={person.id}
                    face={<Face person={person} size="sm" />}
                    label={nameTo(person)}
                    line={[
                      member?.device_name,
                      member?.ready
                        ? member.online
                          ? "Ready"
                          : "Computer is off"
                        : "Still joining",
                    ]
                      .filter(Boolean)
                      .join(", ")}
                    value={here ? "Here now" : undefined}
                  />
                );
              })}
            </RowGroup>
          </View>
        ) : null}
        {mine && !archived ? (
          <View className="gap-1">
            <SectionHeading title="Your agent’s questions" />
            <RowGroup note="Off by default. Permission requests, plans, and secrets always stay with you.">
              <SwitchRow
                label="Let teammates answer plain questions from my agent"
                line="Teammates’ answers are outside text and never grant permissions."
                on={Boolean(mine.allow_teammate_answers)}
                disabled={savingQuestions}
                onChange={(checked) => void toggleQuestionSharing(checked, true)}
              />
            </RowGroup>
          </View>
        ) : null}
        {mine?.ready && !archived ? <Joining workspace={workspace} /> : null}
      </ScrollView>
      <ActionSheet open={step === "menu"} onClose={close} label="Workspace actions" rows={rows} />
      <SharedAccessSheet open={step === "access"} onClose={close} workspace={workspace} />
      <SharedTransferSheet
        open={step === "transfer"}
        onClose={close}
        workspace={workspace}
        canCreate={manages && !archived}
        onChanged={reloadTransfers}
      />
      <NameSheet
        open={step === "rename"}
        onClose={close}
        title="Rename workspace"
        start={name}
        confirm="Rename"
        onConfirm={(to) => change(workspace, { name: to })}
      />
      <ConfirmSheet
        danger
        open={step === "leave"}
        onClose={close}
        title={`Leave “${name}”?`}
        body="Your waiting messages leave the queue, and what you wrote stays. You can join again later."
        confirm="Leave"
        onConfirm={async () => {
          await leave(workspace);
          navigation.goBack();
        }}
      />
    </View>
  );
}
