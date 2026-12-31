import { useCallback, useEffect, useState } from "react";
import {
  CheckSquare,
  ExternalLink,
  FileText,
  Globe,
  Link2,
  Lock,
  Pencil,
  Plus,
  Trash2,
} from "lucide-react";
import {
  Button,
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
  Field,
  IconButton,
  Input,
  MenuItem,
  notify,
  OptionSelect,
  Popover,
  PopoverContent,
  PopoverTrigger,
  reorderIds,
  Text,
  Textarea,
  usePointerReorder,
} from "@misty-ui/desktop";
import type { ChannelLinkKind, SpaceChannelLink } from "@misty/work/spaces/conversationTypes";
import { spacesAPI } from "@/features/spaces/api/api";
import { spaceArtifactsPath } from "@/features/spaces/artifacts/artifactsRoute";
import { useSpaceArtifacts } from "@/features/spaces/artifacts/useSpaceArtifacts";
import { updateSpaceConversations } from "@/features/spaces/chat/spaceConversationsResource";
import { useSpacesStore } from "@/features/spaces/list/useSpacesStore";
import { requestOpenRoute } from "@/shared/lib/openRoute";
import { openExternalLink } from "@/shared/platform/openExternalLink";

export function ChannelLinksBar(props: {
  spaceId: string;
  conversationId: string;
  topic: string;
  canWrite: boolean;
  canManage: boolean;
}) {
  const { spaceId, conversationId, topic, canWrite, canManage } = props;
  const [links, setLinks] = useState<SpaceChannelLink[]>([]);
  const [addOpen, setAddOpen] = useState(false);
  const [topicOpen, setTopicOpen] = useState(false);
  const [topicDraft, setTopicDraft] = useState(topic);
  const [kind, setKind] = useState<ChannelLinkKind>("url");
  const [label, setLabel] = useState("");
  const [url, setUrl] = useState("");
  const [targetId, setTargetId] = useState("");
  const [saving, setSaving] = useState(false);
  const artifacts = useSpaceArtifacts(spaceId).artifacts;

  useEffect(() => {
    setTopicDraft(topic);
  }, [topic]);

  const load = useCallback(async () => {
    try {
      const next = await spacesAPI.channelLinks(spaceId, conversationId);
      setLinks(next);
    } catch {
      // Keep last known links on transient failure
    }
  }, [spaceId, conversationId]);

  useEffect(() => {
    void load();
    const onEvent = (event: Event) => {
      const detail = (event as CustomEvent<{ space_id?: string }>).detail;
      if (detail?.space_id === spaceId) void load();
    };
    window.addEventListener("misty:space-conversation-event", onEvent);
    return () => window.removeEventListener("misty:space-conversation-event", onEvent);
  }, [spaceId, conversationId, load]);

  const saveTopic = async (next: string) => {
    const trimmed = next.trim();
    if (trimmed === topic.trim()) return;
    const prev = topic;
    try {
      if (conversationId) {
        const updated = await spacesAPI.updateConversationTopic(spaceId, conversationId, trimmed);
        updateSpaceConversations(spaceId, (current) =>
          current.map((item) =>
            item.id === updated.id ? { ...item, topic: updated.topic } : item,
          ),
        );
      } else {
        const updated = await spacesAPI.setGeneralChannelTopic(spaceId, trimmed);
        useSpacesStore.setState((state) => ({
          spaces: state.spaces.map((item) =>
            item.id === spaceId
              ? { ...item, general_channel_topic: updated.general_channel_topic }
              : item,
          ),
        }));
      }
      notify({
        message: trimmed ? "Channel topic updated." : "Channel topic cleared.",
        action: {
          label: "Undo",
          onSelect: () => void saveTopic(prev),
        },
      });
    } catch (error) {
      setTopicDraft(prev);
      notify({
        message: error instanceof Error ? error.message : "Could not update channel topic.",
        tone: "error",
      });
    }
  };

  const addLink = async () => {
    if (saving) return;
    const cleanLabel = label.trim();
    if (!cleanLabel) return;
    setSaving(true);
    try {
      const created = await spacesAPI.createChannelLink(spaceId, {
        conversation_id: conversationId || undefined,
        kind,
        label: cleanLabel,
        url: kind === "url" ? url.trim() : undefined,
        target_id: kind === "url" ? undefined : targetId.trim(),
      });
      setLinks((current) => [...current, created]);
      setLabel("");
      setUrl("");
      setTargetId("");
      setAddOpen(false);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not add channel link.",
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  const removeLink = async (link: SpaceChannelLink) => {
    const previous = links;
    setLinks((current) => current.filter((item) => item.id !== link.id));
    try {
      await spacesAPI.deleteChannelLink(spaceId, link.id);
      notify({
        message: `Removed "${link.label}".`,
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .createChannelLink(spaceId, {
                conversation_id: conversationId || undefined,
                kind: link.kind,
                label: link.label,
                url: link.url,
                target_id: link.target_id,
              })
              .then((restored) => setLinks((current) => [...current, restored]))
              .catch(() => undefined);
          },
        },
      });
    } catch {
      setLinks(previous);
      notify({ message: "Could not remove link.", tone: "error" });
    }
  };

  const reorder = usePointerReorder({
    scope: `channel-links:${spaceId}:${conversationId || "general"}`,
    axis: "x",
    getDrag: (id) => {
      if (!canWrite) return null;
      const found = links.find((item) => item.id === id);
      return found ? { id, label: found.label } : null;
    },
    onDrop: (drag, target, after) => {
      const ids = links.map((item) => item.id);
      const nextIds = reorderIds(ids, [drag.id], target, after);
      const byId = new Map(links.map((item) => [item.id, item]));
      setLinks(nextIds.map((id) => byId.get(id)!).filter(Boolean));
      void spacesAPI.reorderChannelLinks(spaceId, conversationId, nextIds).catch(() => void load());
    },
    onKeyboardMove: (id, direction) => {
      const ids = links.map((item) => item.id);
      const idx = ids.indexOf(id);
      const target = ids[idx + direction];
      if (!target) return;
      const nextIds = reorderIds(ids, [id], target, direction === 1);
      const byId = new Map(links.map((item) => [item.id, item]));
      setLinks(nextIds.map((itemId) => byId.get(itemId)!).filter(Boolean));
      void spacesAPI.reorderChannelLinks(spaceId, conversationId, nextIds).catch(() => void load());
    },
  });

  const openLink = (link: SpaceChannelLink) => {
    if (!link.accessible) return;
    if (link.kind === "url" && link.url) {
      void openExternalLink(link.url);
    } else if (link.kind === "artifact" && link.target_id) {
      requestOpenRoute(spaceArtifactsPath(spaceId, link.target_id));
    } else if (link.kind === "task" && link.target_id) {
      requestOpenRoute(
        `/spaces/${encodeURIComponent(spaceId)}/tasks/${encodeURIComponent(link.target_id)}`,
      );
    } else if (link.kind === "file" && link.target_id) {
      requestOpenRoute(spaceArtifactsPath(spaceId, link.target_id));
    }
  };

  if (links.length === 0 && !canWrite && !canManage) return null;

  return (
    <div
      data-slot="channel-links-bar"
      className="flex min-h-9 flex-none items-center gap-1.5 overflow-x-auto border-b border-edge-faint px-3 py-1 [scrollbar-width:none] [&::-webkit-scrollbar]:hidden"
      {...reorder}
    >
      {links.map((link) => {
        const icon = !link.accessible
          ? Lock
          : link.kind === "url"
            ? Globe
            : link.kind === "task"
              ? CheckSquare
              : link.kind === "artifact"
                ? FileText
                : ExternalLink;
        const button = (
          <div key={link.id} data-reorder-item={link.id} data-reorder-handle="">
            <Button
              type="button"
              variant="quiet"
              size="sm"
              icon={icon}
              disabled={!link.accessible}
              onClick={() => openLink(link)}
            >
              {link.label}
            </Button>
          </div>
        );
        if (!canWrite) return button;
        return (
          <ContextMenu key={link.id}>
            <ContextMenuTrigger asChild>{button}</ContextMenuTrigger>
            <ContextMenuContent>
              <MenuItem
                icon={Trash2}
                label="Remove link"
                danger
                onSelect={() => void removeLink(link)}
              />
            </ContextMenuContent>
          </ContextMenu>
        );
      })}

      {canWrite ? (
        <Popover open={addOpen} onOpenChange={setAddOpen}>
          <PopoverTrigger asChild>
            <Button type="button" variant="quiet" size="sm" icon={Plus}>
              {links.length === 0 ? "Add link" : "Link"}
            </Button>
          </PopoverTrigger>
          <PopoverContent kind="panel" size="sm" align="start">
            <div className="grid gap-3">
              <Field label="Type">
                <OptionSelect
                  value={kind}
                  onValueChange={(value) => setKind(value as ChannelLinkKind)}
                  options={[
                    { value: "url", label: "Web link" },
                    { value: "artifact", label: "Library page" },
                    { value: "task", label: "Task" },
                    { value: "file", label: "File" },
                  ]}
                />
              </Field>
              {kind === "artifact" && artifacts.length > 0 ? (
                <Field label="Library page">
                  <OptionSelect
                    value={targetId}
                    onValueChange={(value) => {
                      setTargetId(value);
                      const match = artifacts.find((item) => item.id === value);
                      if (match && !label) setLabel(match.name);
                    }}
                    options={artifacts.map((item) => ({ value: item.id, label: item.name }))}
                  />
                </Field>
              ) : kind === "url" ? (
                <Field label="URL">
                  <Input
                    placeholder="https://..."
                    value={url}
                    onChange={(event) => setUrl(event.target.value)}
                  />
                </Field>
              ) : (
                <Field label={kind === "task" ? "Task ID" : "File ID"}>
                  <Input
                    placeholder={kind === "task" ? "task_..." : "art_..."}
                    value={targetId}
                    onChange={(event) => setTargetId(event.target.value)}
                  />
                </Field>
              )}
              <Field label="Label">
                <Input
                  maxLength={120}
                  placeholder="Design docs"
                  value={label}
                  onChange={(event) => setLabel(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") {
                      event.preventDefault();
                      void addLink();
                    }
                  }}
                />
              </Field>
              <div className="flex justify-end">
                <Button
                  type="button"
                  variant="primary"
                  size="sm"
                  icon={Link2}
                  disabled={
                    saving || !label.trim() || (kind === "url" ? !url.trim() : !targetId.trim())
                  }
                  onClick={() => void addLink()}
                >
                  Add
                </Button>
              </div>
            </div>
          </PopoverContent>
        </Popover>
      ) : null}

      {canManage ? (
        <Popover
          open={topicOpen}
          onOpenChange={(next) => {
            if (!next) void saveTopic(topicDraft);
            setTopicOpen(next);
          }}
        >
          <PopoverTrigger asChild>
            <IconButton label={topic ? "Edit channel topic" : "Set channel topic"}>
              <Pencil />
            </IconButton>
          </PopoverTrigger>
          <PopoverContent kind="panel" size="sm" align="start">
            <div className="grid gap-2">
              <Field label="Channel topic">
                <Textarea
                  rows={2}
                  maxLength={500}
                  placeholder="What this channel is for"
                  value={topicDraft}
                  onChange={(event) => setTopicDraft(event.target.value)}
                  onBlur={() => void saveTopic(topicDraft)}
                />
              </Field>
              <Text size="caption" tone="muted" wrap>
                Changes save automatically.
              </Text>
            </div>
          </PopoverContent>
        </Popover>
      ) : null}
    </div>
  );
}
