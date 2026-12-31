import type { ReactElement, ReactNode } from "react";
import { Bookmark, Check, Hash, Trash2 } from "lucide-react";
import { CountMark, ListRow, MenuItem, PaneLoading, StateMark, notify } from "@misty-ui/desktop";
import { conversationPath, spaceChatPath, spacesAPI } from "@/features/spaces";
import type { SavedMessage, UnreadChannelSummary } from "@misty/work/spaces/dueJobsApi";

export function InboxUnreadList(props: {
  loading: boolean;
  items: UnreadChannelSummary[];
  mark: (icon: ReactNode) => ReactElement;
  openRoute: (route: string) => void;
  onMarkedRead: (spaceId: string, conversationId: string) => void;
}) {
  if (props.loading && props.items.length === 0) {
    return <PaneLoading label="Loading unread channels" inline />;
  }
  return (
    <>
      {props.items.map((item) => {
        const targetRoute = item.conversation_id
          ? conversationPath(item.space_id, { id: item.conversation_id })
          : spaceChatPath(item.space_id);
        const label =
          item.audience === "direct" || item.audience === "group"
            ? `${item.title} (${item.space_name})`
            : `#${item.title} (${item.space_name})`;
        const preview = item.latest_sender_name
          ? `${item.latest_sender_name}: ${item.latest_preview || "New message"}`
          : item.latest_preview || `${item.unread_count} unread`;
        return (
          <ListRow
            key={`${item.space_id}:${item.conversation_id || "general"}`}
            leading={props.mark(<Hash />)}
            label={label}
            description={preview}
            badge={
              item.mention_count > 0 ? (
                <CountMark count={item.mention_count} label={`${item.mention_count} mentions`} />
              ) : (
                <StateMark kind="unread" />
              )
            }
            state={item.latest_at ? { kind: "time", at: Date.parse(item.latest_at) } : undefined}
            onOpen={() => props.openRoute(targetRoute)}
            menu={
              <MenuItem
                icon={Check}
                label="Mark as read"
                onSelect={() => {
                  const req = item.conversation_id
                    ? spacesAPI.markConversationRead(item.space_id, item.conversation_id, 0)
                    : spacesAPI.markRead(item.space_id, 0);
                  void req
                    .then(() => props.onMarkedRead(item.space_id, item.conversation_id ?? ""))
                    .catch(() =>
                      notify({ message: "Could not mark channel read.", tone: "error" }),
                    );
                }}
              />
            }
          />
        );
      })}
    </>
  );
}

export function InboxLaterList(props: {
  loading: boolean;
  items: SavedMessage[];
  mark: (icon: ReactNode) => ReactElement;
  openRoute: (route: string) => void;
  onRemoved: (messageId: string) => void;
  onReload: () => void;
}) {
  if (props.loading && props.items.length === 0) {
    return <PaneLoading label="Loading saved messages" inline />;
  }
  return (
    <>
      {props.items.map((item) => {
        const base = item.conversation_id
          ? conversationPath(item.space_id, { id: item.conversation_id })
          : spaceChatPath(item.space_id);
        const route = `${base}${base.includes("?") ? "&" : "?"}message=${encodeURIComponent(item.message_id)}`;
        return (
          <ListRow
            key={item.message_id}
            leading={props.mark(<Bookmark />)}
            label={`${item.sender_name} in #${item.channel_name} (${item.space_name})`}
            description={item.note ? `${item.note} — ${item.preview}` : item.preview}
            state={{ kind: "time", at: Date.parse(item.saved_at) }}
            onOpen={() => props.openRoute(route)}
            menu={
              <MenuItem
                icon={Trash2}
                label="Remove from Later"
                onSelect={() => {
                  void spacesAPI
                    .unsaveMessage(item.message_id)
                    .then(() => {
                      props.onRemoved(item.message_id);
                      notify({
                        message: "Removed from Later.",
                        action: {
                          label: "Undo",
                          onSelect: () => {
                            void spacesAPI
                              .saveMessage(item.space_id, item.message_id, item.note)
                              .then(() => props.onReload())
                              .catch(() => undefined);
                          },
                        },
                      });
                    })
                    .catch(() =>
                      notify({ message: "Could not remove saved item.", tone: "error" }),
                    );
                }}
              />
            }
          />
        );
      })}
    </>
  );
}
