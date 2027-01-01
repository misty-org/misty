import {
  BottomSheet,
  ChatRow,
  EmptyState,
  Notice,
  SearchField,
  SectionHeading,
  SwipeRow,
} from "@misty-ui/mobile";
import * as Clipboard from "expo-clipboard";
import { Copy, Trash2 } from "lucide-react-native";
import { useEffect, useMemo, useState } from "react";
import { shortTime } from "@/features/spaces/chats/time";
import { useAgents } from "@/state/agentStore";
import { useBots } from "@/state/botStore";
import { useChats } from "@/state/chatStore";
import { useStore } from "@/state/store";
import { removeUnsent, textOfUnsent, useUnsentOf } from "@/state/unsentStore";

export interface MobileDraftTarget {
  localKey: string;
  draftKey: string;
  targetKind: string;
  targetId: string;
  title: string;
  subtitle: string;
  body: string;
  updatedAt: number;
}

/** Searchable list of unsent drafts persisted on this phone and synced across devices. */
export function DraftsSheet(props: {
  open: boolean;
  onClose: () => void;
  onOpenConversation: (id: string) => void;
  onOpenShared: (spaceId: string, id: string) => void;
  onOpenNew: () => void;
}) {
  if (!props.open) return null;
  return <OpenDraftsSheet {...props} />;
}

function OpenDraftsSheet({
  open,
  onClose,
  onOpenConversation,
  onOpenShared,
  onOpenNew,
}: {
  open: boolean;
  onClose: () => void;
  onOpenConversation: (id: string) => void;
  onOpenShared: (spaceId: string, id: string) => void;
  onOpenNew: () => void;
}) {
  const drafts = useAgents((state) => state.drafts);
  const draftMeta = useAgents((state) => state.draftMeta);
  const conversations = useStore((state) => state.conversations);
  const computers = useStore((state) => state.computers);
  const bots = useBots((state) => state.bots);
  const spaceId = useChats((state) => state.spaceId);
  // One whose chat is gone can be reached only from here.
  const unsent = useUnsentOf();
  const [query, setQuery] = useState("");
  const [problem, setProblem] = useState<string>();

  useEffect(() => {
    if (!open) {
      setQuery("");
      setProblem(undefined);
      return;
    }
    void useAgents
      .getState()
      .syncDrafts()
      .catch((reason: unknown) => {
        setProblem(reason instanceof Error ? reason.message : "Couldn't refresh synced drafts.");
      });
  }, [open]);

  const items = useMemo<MobileDraftTarget[]>(() => {
    const out: MobileDraftTarget[] = [];
    for (const [localKey, body] of Object.entries(drafts)) {
      if (!body || !body.trim()) continue;
      const meta = draftMeta[localKey];
      const conv = conversations.find((c) => c.id === localKey || c.id === meta?.targetId);
      const bot = bots.find(
        (b) => localKey === `bot:${b.id}` || b.id === meta?.targetId?.split(":")[0],
      );
      const device = meta?.deviceId
        ? computers.find((c) => c.id === meta.deviceId)?.name
        : undefined;
      const title =
        conv?.title ||
        bot?.name ||
        meta?.title ||
        (localKey.startsWith("shared:")
          ? "Shared chat"
          : localKey.startsWith("new")
            ? "New conversation"
            : "Unsent draft");
      const subtitle = [meta?.folderLabel, device].filter(Boolean).join(", ");
      out.push({
        localKey,
        draftKey: meta?.draftKey ?? localKey,
        targetKind: meta?.targetKind ?? (localKey.startsWith("shared:") ? "shared" : "thread"),
        targetId: meta?.targetId ?? localKey,
        title,
        subtitle,
        body,
        updatedAt: meta?.updatedAt ?? 0,
      });
    }
    return out.sort((a, b) => b.updatedAt - a.updatedAt || a.title.localeCompare(b.title));
  }, [bots, computers, conversations, draftMeta, drafts]);

  const filtered = useMemo(() => {
    const q = query.trim().toLowerCase();
    if (!q) return items;
    const terms = q.split(/\s+/).filter(Boolean);
    return items.filter((item) => {
      const hay = `${item.title} ${item.subtitle} ${item.body}`.toLowerCase();
      return terms.every((term) => hay.includes(term));
    });
  }, [items, query]);

  const waiting = unsent
    .map((item) => ({
      item,
      text: textOfUnsent(item),
      chat: conversations.find((chat) => chat.id === item.conversationId),
    }))
    .filter(({ text, chat }) =>
      `${chat?.title ?? ""} ${text}`.toLowerCase().includes(query.trim().toLowerCase()),
    );

  const handleOpen = (item: MobileDraftTarget) => {
    onClose();
    if (item.targetKind === "shared" && spaceId) {
      onOpenShared(spaceId, item.targetId);
      return;
    }
    if (item.localKey === "new" || item.localKey.startsWith("new/")) {
      onOpenNew();
      return;
    }
    const conv = conversations.find((c) => c.id === item.localKey || c.id === item.targetId);
    if (conv) {
      onOpenConversation(conv.id);
      return;
    }
    void Clipboard.setStringAsync(item.body);
  };

  return (
    <BottomSheet full open={open} onClose={onClose} title="Drafts">
      <SearchField
        label="Search unsent drafts"
        value={query}
        onChangeText={setQuery}
        className="mx-3 mb-2"
      />
      {problem ? (
        <Notice
          tone="error"
          message={problem}
          action={{ label: "Dismiss", onPress: () => setProblem(undefined) }}
          className="mx-3 mb-2"
        />
      ) : null}
      {waiting.length ? <SectionHeading title="Not sent yet" count={waiting.length} /> : null}
      {waiting.map(({ item, text, chat }) => (
        <SwipeRow
          key={item.id}
          actions={[
            { label: "Copy", icon: Copy, onPress: () => void Clipboard.setStringAsync(text) },
            {
              label: "Delete",
              icon: Trash2,
              danger: true,
              onPress: () => void removeUnsent(item.id),
            },
          ]}
        >
          {() => (
            <ChatRow
              face={null}
              name={chat?.title || (chat ? "New conversation" : "Deleted chat")}
              line={item.problem ?? (text.replace(/\s+/g, " ").trim() || "Files")}
              when={shortTime(Date.parse(item.createdAt))}
              onPress={() => {
                if (!chat) return void Clipboard.setStringAsync(text);
                onClose();
                onOpenConversation(chat.id);
              }}
            />
          )}
        </SwipeRow>
      ))}
      {waiting.length && filtered.length ? <SectionHeading title="Drafts" /> : null}
      {filtered.map((item) => (
        <SwipeRow
          key={item.localKey}
          actions={[
            {
              label: "Copy",
              icon: Copy,
              onPress: () => void Clipboard.setStringAsync(item.body),
            },
            {
              label: "Delete",
              icon: Trash2,
              danger: true,
              onPress: () => useAgents.getState().write(item.localKey, ""),
            },
          ]}
        >
          {() => (
            <ChatRow
              face={null}
              name={item.title}
              line={item.body.replace(/\s+/g, " ").trim()}
              when={item.updatedAt ? shortTime(item.updatedAt) : undefined}
              onPress={() => handleOpen(item)}
            />
          )}
        </SwipeRow>
      ))}
      {!filtered.length && !waiting.length ? (
        <EmptyState
          title={query.trim() ? `No drafts match “${query.trim()}”` : "No unsent drafts"}
          line="Anything you type in a chat and leave unsent stays here across your devices."
        />
      ) : null}
    </BottomSheet>
  );
}
