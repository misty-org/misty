import { useEffect, useMemo, useState, type FormEvent } from "react";
import { Settings2, Tag, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Field,
  IconButton,
  Input,
  Popover,
  PopoverContent,
  PopoverTrigger,
  Segment,
  SegmentTrack,
  Separator,
  SettingsRow,
  Switch,
  Text,
  Textarea,
  notify,
} from "@misty-ui/desktop";
import { spacesAPI } from "@/features/spaces/api/api";
import type {
  ForumLayout,
  SpaceConversation,
  SpaceForumTag,
  SpaceThread,
} from "@/features/spaces/api/dto/entities";
import { reloadSpaceConversations } from "@/features/spaces/chat/spaceConversationsResource";

export function ForumPostTagsPopover({
  spaceId,
  thread,
  tags,
  canUseModerated,
  onUpdated,
}: {
  spaceId: string;
  thread: SpaceThread;
  tags: SpaceForumTag[];
  canUseModerated: boolean;
  onUpdated: (next: SpaceThread) => void;
}) {
  const [open, setOpen] = useState(false);
  const [saving, setSaving] = useState(false);
  const active = useMemo(() => new Set(thread.tag_ids ?? []), [thread.tag_ids]);
  if (tags.length === 0) return null;

  const toggle = async (tag: SpaceForumTag) => {
    if (saving || (tag.moderated && !canUseModerated)) return;
    const next = active.has(tag.id)
      ? (thread.tag_ids ?? []).filter((id) => id !== tag.id)
      : [...(thread.tag_ids ?? []), tag.id];
    setSaving(true);
    try {
      const res = await spacesAPI.setThreadTags(spaceId, thread.root.id, next);
      onUpdated(res.thread);
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not update post tags.",
        tone: "error",
      });
    } finally {
      setSaving(false);
    }
  };

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <IconButton label="Post tags" aria-pressed={open}>
          <Tag />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent align="end">
        <div className="flex w-60 flex-col gap-2 p-1">
          <Text size="control" weight="semibold" tone="bright">
            Post tags
          </Text>
          <div className="flex flex-wrap gap-1.5">
            {tags.map((tag) => {
              const selected = active.has(tag.id);
              const blocked = Boolean(tag.moderated && !canUseModerated);
              return (
                <Button
                  key={tag.id}
                  type="button"
                  variant={selected ? "primary" : "secondary"}
                  disabled={saving || blocked}
                  onClick={() => void toggle(tag)}
                >
                  {`${tag.emoji ? `${tag.emoji} ` : ""}${tag.name}`}
                </Button>
              );
            })}
          </div>
        </div>
      </PopoverContent>
    </Popover>
  );
}

export function ForumSettingsPopover({
  spaceId,
  conversation,
  onUpdated,
}: {
  spaceId: string;
  conversation: SpaceConversation;
  onUpdated: (next: SpaceConversation) => void;
}) {
  const [open, setOpen] = useState(false);
  const [guidelines, setGuidelines] = useState(conversation.forum_guidelines ?? "");
  const [tagName, setTagName] = useState("");
  const [tagEmoji, setTagEmoji] = useState("");
  const [tagModerated, setTagModerated] = useState(false);
  const [addingTag, setAddingTag] = useState(false);

  useEffect(() => {
    setGuidelines(conversation.forum_guidelines ?? "");
  }, [conversation.forum_guidelines]);

  const patchSettings = async (
    patch: {
      forum_guidelines?: string;
      forum_require_tag?: boolean;
      forum_default_layout?: ForumLayout;
    },
    previous: {
      forum_guidelines?: string;
      forum_require_tag?: boolean;
      forum_default_layout?: ForumLayout;
    },
    message: string,
  ) => {
    try {
      const saved = await spacesAPI.updateForumSettings(spaceId, conversation.id, patch);
      onUpdated(saved);
      notify({
        message,
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .updateForumSettings(spaceId, conversation.id, previous)
              .then(onUpdated)
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not save forum settings.",
        tone: "error",
      });
    }
  };

  const commitGuidelines = () => {
    const clean = guidelines.trim();
    const prev = (conversation.forum_guidelines ?? "").trim();
    if (clean === prev) return;
    void patchSettings(
      { forum_guidelines: clean },
      { forum_guidelines: prev },
      "Updated forum guidelines.",
    );
  };

  const addTag = async (event: FormEvent) => {
    event.preventDefault();
    const name = tagName.trim();
    if (!name || addingTag) return;
    setAddingTag(true);
    try {
      const created = await spacesAPI.createForumTag(spaceId, conversation.id, {
        name,
        emoji: tagEmoji.trim(),
        moderated: tagModerated,
      });
      onUpdated({
        ...conversation,
        forum_tags: [...(conversation.forum_tags ?? []), created],
      });
      setTagName("");
      setTagEmoji("");
      setTagModerated(false);
      notify({
        message: `Added tag "${created.name}".`,
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .deleteForumTag(spaceId, conversation.id, created.id)
              .then(() => reloadSpaceConversations(spaceId))
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not add tag.",
        tone: "error",
      });
    } finally {
      setAddingTag(false);
    }
  };

  const deleteTag = async (tag: SpaceForumTag) => {
    try {
      await spacesAPI.deleteForumTag(spaceId, conversation.id, tag.id);
      onUpdated({
        ...conversation,
        forum_tags: (conversation.forum_tags ?? []).filter((item) => item.id !== tag.id),
      });
      notify({
        message: `Removed tag "${tag.name}".`,
        action: {
          label: "Undo",
          onSelect: () => {
            void spacesAPI
              .createForumTag(spaceId, conversation.id, {
                name: tag.name,
                emoji: tag.emoji,
                moderated: tag.moderated,
              })
              .then(() => reloadSpaceConversations(spaceId))
              .catch(() => undefined);
          },
        },
      });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not remove tag.",
        tone: "error",
      });
    }
  };

  return (
    <Popover open={open} onOpenChange={setOpen}>
      <PopoverTrigger asChild>
        <IconButton label="Forum settings" aria-pressed={open}>
          <Settings2 />
        </IconButton>
      </PopoverTrigger>
      <PopoverContent align="end">
        <div className="flex w-96 flex-col gap-3 p-1">
          <Text size="control" weight="semibold" tone="bright">
            Forum settings
          </Text>
          <SettingsRow label="Require a tag" description="Members must pick a tag when posting.">
            <Switch
              checked={Boolean(conversation.forum_require_tag)}
              onCheckedChange={(checked) =>
                void patchSettings(
                  { forum_require_tag: checked },
                  { forum_require_tag: Boolean(conversation.forum_require_tag) },
                  checked ? "Posts now require a tag." : "Tags are now optional.",
                )
              }
            />
          </SettingsRow>
          <SettingsRow label="Default layout">
            <SegmentTrack role="radiogroup" aria-label="Default forum layout">
              <Segment
                role="radio"
                aria-checked={(conversation.forum_default_layout ?? "list") === "list"}
                onClick={() =>
                  void patchSettings(
                    { forum_default_layout: "list" },
                    { forum_default_layout: conversation.forum_default_layout ?? "list" },
                    "Default layout set to List.",
                  )
                }
              >
                List
              </Segment>
              <Segment
                role="radio"
                aria-checked={conversation.forum_default_layout === "gallery"}
                onClick={() =>
                  void patchSettings(
                    { forum_default_layout: "gallery" },
                    { forum_default_layout: conversation.forum_default_layout ?? "list" },
                    "Default layout set to Gallery.",
                  )
                }
              >
                Gallery
              </Segment>
            </SegmentTrack>
          </SettingsRow>
          <Field label="Posting guidelines">
            <Textarea
              rows={3}
              maxLength={2000}
              value={guidelines}
              onChange={(event) => setGuidelines(event.target.value)}
              onBlur={commitGuidelines}
              placeholder="Share guidelines for new posts"
            />
          </Field>
          <Separator />
          <div className="flex flex-col gap-2">
            <Text size="meta" weight="medium" tone="bright">
              Tags
            </Text>
            {(conversation.forum_tags ?? []).length === 0 ? (
              <Text size="meta" tone="muted" wrap>
                No tags yet.
              </Text>
            ) : (
              <div className="flex flex-col gap-1">
                {(conversation.forum_tags ?? []).map((tag) => (
                  <div
                    key={tag.id}
                    className="flex items-center justify-between gap-2 rounded-sm px-2 py-1 hover:bg-row-hover"
                  >
                    <div className="flex min-w-0 items-center gap-1.5">
                      <Text size="meta" tone="default">
                        {`${tag.emoji ? `${tag.emoji} ` : ""}${tag.name}`}
                      </Text>
                      {tag.moderated ? <Badge>Moderated</Badge> : null}
                    </div>
                    <IconButton label={`Remove ${tag.name}`} onClick={() => void deleteTag(tag)}>
                      <Trash2 />
                    </IconButton>
                  </div>
                ))}
              </div>
            )}
            <form onSubmit={(event) => void addTag(event)} className="flex items-center gap-1.5">
              <Input
                value={tagEmoji}
                onChange={(event) => setTagEmoji(event.target.value)}
                placeholder="Emoji"
                maxLength={4}
                aria-label="Tag emoji"
                className="w-16"
              />
              <Input
                value={tagName}
                onChange={(event) => setTagName(event.target.value)}
                placeholder="New tag name"
                maxLength={40}
                aria-label="Tag name"
                className="min-w-0 flex-1"
              />
              <Button type="submit" variant="secondary" disabled={!tagName.trim() || addingTag}>
                Add
              </Button>
            </form>
          </div>
        </div>
      </PopoverContent>
    </Popover>
  );
}
