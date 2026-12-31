import { useMemo, useState } from "react";
import { Hash, Users } from "lucide-react";
import {
  Badge,
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogHeader,
  DialogTitle,
  EmptyState,
  ListRow,
  notify,
  SearchField,
  Text,
} from "@misty-ui/desktop";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { spaceCan } from "@/features/spaces/roles/useSpaceRoles";
import { isPrivateAudience } from "@misty/work/spaces/channelAudience";
import { spacesAPI } from "@/features/spaces/api/api";
import type { SpaceConversation } from "@/features/spaces/api/dto/entities";
import { useSpaceConversations } from "./useSpaceConversations";

const dateFormat = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

function formatLastActive(iso?: string | null): string {
  if (!iso) return "";
  const parsed = new Date(iso);
  if (Number.isNaN(parsed.getTime())) return "";
  return `Active ${dateFormat.format(parsed)}`;
}

export function BrowseChannelsDialog(props: {
  spaceId: string;
  open: boolean;
  onOpenChange(open: boolean): void;
  onOpenChannel(conversation: SpaceConversation): void;
}) {
  const { spaceId, open, onOpenChange, onOpenChannel } = props;
  const { conversations, upsert, reload } = useSpaceConversations(spaceId);
  const space = useSpacesStore((state) => state.spaces.find((item) => item.id === spaceId));
  const canArchive =
    space?.role === "owner" ||
    spaceCan(space, "channels.manage") ||
    spaceCan(space, "channels.archive");
  const [query, setQuery] = useState("");
  const [busyId, setBusyId] = useState("");

  const openChannels = useMemo(() => {
    const q = query.trim().toLowerCase();
    return conversations
      .filter(
        (channel) =>
          !isPrivateAudience(channel) &&
          channel.kind !== "voice" &&
          (!q ||
            channel.title.toLowerCase().includes(q) ||
            (channel.topic ?? "").toLowerCase().includes(q)),
      )
      .sort((a, b) => a.title.localeCompare(b.title));
  }, [conversations, query]);

  const join = async (channel: SpaceConversation) => {
    setBusyId(channel.id);
    try {
      const updated = await spacesAPI.joinConversation(spaceId, channel.id);
      upsert(updated);
      void reload().catch(() => undefined);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not join channel.",
        tone: "error",
      });
    } finally {
      setBusyId("");
    }
  };

  const leave = async (channel: SpaceConversation) => {
    setBusyId(channel.id);
    try {
      await spacesAPI.leaveConversation(spaceId, channel.id);
      upsert({ ...channel, joined: false, unread_count: 0 });
      void reload().catch(() => undefined);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not leave channel.",
        tone: "error",
      });
    } finally {
      setBusyId("");
    }
  };

  return (
    <Dialog open={open} onOpenChange={onOpenChange}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <DialogTitle>Browse channels</DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-3">
          <SearchField
            wide
            autoFocus
            aria-label="Search channels"
            placeholder="Find a channel"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            onClear={() => setQuery("")}
          />
          {openChannels.length === 0 ? (
            <EmptyState
              icon={Hash}
              title={query.trim() ? "No matching channels" : "No other channels yet"}
              line={
                query.trim()
                  ? "Try a different search."
                  : "Channels created in this Space will appear here."
              }
            />
          ) : (
            <div className="grid gap-1">
              {openChannels.map((channel) => {
                const joined = channel.joined !== false;
                const archived = Boolean(channel.archived_at);
                const count = channel.member_count ?? channel.participants.length;
                const last = formatLastActive(channel.last_message_at);
                const metaParts = [
                  channel.topic?.trim(),
                  `${count} ${count === 1 ? "member" : "members"}`,
                  last,
                ].filter(Boolean);
                const busy = busyId === channel.id;
                return (
                  <ListRow
                    key={channel.id}
                    label={`#${channel.title}`}
                    badge={archived ? <Badge>Archived</Badge> : undefined}
                    description={metaParts.join(", ")}
                    onClick={() => {
                      onOpenChange(false);
                      onOpenChannel(channel);
                    }}
                    trailing={
                      <div
                        className="flex shrink-0 items-center gap-1.5"
                        onClick={(event) => event.stopPropagation()}
                      >
                        {archived ? (
                          canArchive ? (
                            <Button
                              type="button"
                              variant="secondary"
                              size="sm"
                              disabled={busy}
                              onClick={() => {
                                setBusyId(channel.id);
                                void spacesAPI
                                  .archiveConversation(spaceId, channel.id, false)
                                  .then((updated) => {
                                    upsert(updated);
                                    void reload().catch(() => undefined);
                                  })
                                  .catch(() =>
                                    notify({
                                      message: "Could not unarchive channel.",
                                      tone: "error",
                                    }),
                                  )
                                  .finally(() => setBusyId(""));
                              }}
                            >
                              Unarchive
                            </Button>
                          ) : null
                        ) : joined ? (
                          <Button
                            type="button"
                            variant="quiet"
                            size="sm"
                            disabled={busy}
                            onClick={() => void leave(channel)}
                          >
                            Leave
                          </Button>
                        ) : (
                          <Button
                            type="button"
                            variant="primary"
                            size="sm"
                            disabled={busy}
                            onClick={() => void join(channel)}
                          >
                            Join
                          </Button>
                        )}
                      </div>
                    }
                  />
                );
              })}
            </div>
          )}
          <Text size="caption" tone="muted" className="flex items-center gap-1.5">
            <Users aria-hidden="true" />
            Click any channel to preview it before joining.
          </Text>
        </DialogBody>
      </DialogContent>
    </Dialog>
  );
}
