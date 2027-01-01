import {
  sharedBuildTurnsAsSharedTurns,
  type SharedBuildChatSummary,
} from "@misty/live/spaces/sharedBuildChats";
import type { SharedChat, SharedWorkspace } from "@misty/live/spaces/sharedWorkspaces";
import {
  Badge,
  Button,
  EmptyState,
  IconButton,
  KeyboardPage,
  Notice,
  PageHeader,
  PaneLoading,
  Text,
} from "@misty-ui/mobile";
import type { NativeStackScreenProps } from "@react-navigation/native-stack";
import { CopyPlus } from "lucide-react-native";
import { useEffect, useMemo, useState } from "react";
import { ScrollView, View } from "react-native";
import { useSafeAreaInsets } from "react-native-safe-area-context";
import { useOnScreen } from "@/state/onScreen";
import { useHereInSharedChat, useSharedBuildChats } from "@/state/sharedBuildChatsStore";
import { turnOfShared } from "@/state/sharedTurns";
import type { Pages } from "@/app/shell/pages";
import { Closed } from "@/features/build/Closed";
import { Turn } from "@/features/build/Turn";
import { useFollowing } from "@/features/build/useFollowing";
import { CopySharedChatSheet } from "./CopySharedChatSheet";

function syntheticWorkspace(chat: SharedBuildChatSummary): SharedWorkspace {
  return {
    id: chat.session_id,
    space_id: chat.space_id,
    name: chat.title || "Shared Build chat",
    repo_url: "",
    base_branch: "",
    branch: "",
    setup: [],
    setup_version: 0,
    engine_id: chat.engine_id || "claude",
    created_by: chat.owner_user_id,
    state: "active",
    stop_reason: "",
    stopped_by_turn: "",
    created_at: chat.shared_at,
    members: [],
    online: [],
  };
}

/** A Build chat someone shared with the signed-in person, who can read it and copy it to their own agent. */
export function SharedBuildChatScreen({
  route,
  navigation,
}: NativeStackScreenProps<Pages, "SharedBuildChat">) {
  const { sessionId } = route.params;
  const { bottom } = useSafeAreaInsets();
  const data = useSharedBuildChats((state) => state.turnsBySession[sessionId]);
  const revoked = useSharedBuildChats((state) => Boolean(state.revoked[sessionId]));
  const problem = useSharedBuildChats((state) => state.sessionProblems[sessionId]);
  const { loadTurns, loadOlder } = useSharedBuildChats.getState();
  const [older, setOlder] = useState(false);
  const [copyOpen, setCopyOpen] = useState(false);

  useOnScreen("shared build chat", sessionId);
  useEffect(() => {
    void loadTurns(sessionId);
  }, [loadTurns, sessionId]);

  const chat = data?.chat;
  useHereInSharedChat(sessionId, Boolean(chat) && !revoked);
  const sharedTurns = useMemo(
    () =>
      chat && data
        ? sharedBuildTurnsAsSharedTurns(chat, data.turns)
        : [],
    [chat, data],
  );
  const following = useFollowing(`${sharedTurns.length}:${data?.change ?? 0}`);

  const syntheticChat = useMemo<SharedChat | undefined>(
    () =>
      chat
        ? {
            id: chat.session_id,
            title: chat.title,
            created_by: chat.owner_user_id,
            created_at: chat.shared_at,
          }
        : undefined,
    [chat],
  );

  if (revoked) {
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="Shared chat" onBack={navigation.goBack} />
        <EmptyState
          title="Sharing has ended"
          line="The owner stopped sharing this chat, deleted it, or one of you left the Space. Any copy you already made stays in your own account."
        />
      </View>
    );
  }

  if (!data || !chat || !syntheticChat) {
    return (
      <View className="flex-1 bg-charcoal-bg">
        <PageHeader title="Shared chat" onBack={navigation.goBack} />
        <PaneLoading
          label="Opening the shared chat"
          problem={problem || undefined}
          onRetry={() => void loadTurns(sessionId)}
        />
      </View>
    );
  }

  const provenance = `Copied from ${chat.owner_name}’s shared Build chat “${chat.title}” in ${chat.space_name}. Private continuation — nothing here is shared back.`;

  return (
    <View className="flex-1 bg-charcoal-bg">
      <PageHeader
        title={chat.title}
        line={`Shared by ${chat.owner_name} · ${chat.space_name}`}
        onBack={navigation.goBack}
        actions={
          <>
            <Badge label="View only" />
            <IconButton
              label="Copy to my agent"
              icon={CopyPlus}
              onPress={() => setCopyOpen(true)}
            />
          </>
        }
      />
      <KeyboardPage
        reading
        foot={
          <View style={{ paddingBottom: Math.max(bottom, 8) }}>
            <Closed
              line={
                chat.handed
                  ? `${chat.owner_name} handed this chat to you. Copy it to your own agent and carry on there.`
                  : "View only. Copy this chat to your own agent to continue privately."
              }
              action={{ label: "Copy to my agent", onPress: () => setCopyOpen(true) }}
            />
          </View>
        }
      >
        {problem ? (
          <Notice
            tone="error"
            message={problem}
            action={{ label: "Try again", onPress: () => void loadTurns(sessionId) }}
            className="mx-3 mt-2"
          />
        ) : null}
        {!sharedTurns.length ? (
          <EmptyState
            title={chat.title}
            line={`Shared by ${chat.owner_name}. New messages appear here live while sharing is on.`}
          />
        ) : (
          <ScrollView
            {...following.props}
            className="flex-1"
            contentContainerClassName="w-full max-w-3xl self-center gap-6 px-4 py-4"
          >
            {data.hasMore ? (
              <Button
                variant="quiet"
                label="Show earlier messages"
                className="self-center"
                busy={older}
                onPress={() => {
                  setOlder(true);
                  following.hold();
                  void loadOlder(sessionId).finally(() => setOlder(false));
                }}
              />
            ) : null}
            {sharedTurns.map((turn) => (
              <View key={turn.id} className="gap-2">
                <View className="flex-row items-center justify-end gap-2">
                  <Text size="meta" tone="muted">
                    {chat.owner_name}
                  </Text>
                </View>
                <Turn turn={turnOfShared(turn, chat.owner_name)} />
              </View>
            ))}
          </ScrollView>
        )}
      </KeyboardPage>
      <CopySharedChatSheet
        open={copyOpen}
        workspace={syntheticWorkspace(chat)}
        chat={syntheticChat}
        turns={sharedTurns}
        provenance={provenance}
        onClose={() => setCopyOpen(false)}
        onCopied={(conversationId) => navigation.navigate("Conversation", { id: conversationId })}
      />
    </View>
  );
}
