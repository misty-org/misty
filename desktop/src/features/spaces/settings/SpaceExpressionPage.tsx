import { useEffect, useRef, useState, type ReactNode } from "react";
import { Smile, Sticker, Trash2, Upload } from "lucide-react";
import {
  Badge,
  Button,
  ConfirmDeleteDialog,
  Field,
  FileInput,
  IconButton,
  Input,
  ListRow,
  PaneLoading,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import type { SpaceCustomEmoji, SpaceSticker } from "@misty/work/spaces/expressionApi";
import type { Space } from "@/features/spaces/api/dto/entities";
import { spacesAPI } from "@/features/spaces/api/api";
import {
  useCustomEmojiImageUrl,
  useSpaceCustomEmoji,
  useSpaceExpressionStore,
  useSpaceStickers,
  useStickerImageUrl,
} from "@/features/spaces/chat/emoji/spaceExpressionStore";

function sanitizeEmojiName(raw: string): string {
  return raw
    .toLowerCase()
    .replace(/\.[^.]+$/, "")
    .replace(/[^a-z0-9_]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .slice(0, 32);
}

export function SpaceExpressionPage({
  space,
  bar,
}: {
  space: Space;
  bar?: (controls: { start?: ReactNode; actions?: ReactNode }) => ReactNode;
}) {
  const customEmoji = useSpaceCustomEmoji(space.id);
  const stickers = useSpaceStickers(space.id);
  const [loading, setLoading] = useState(true);

  const [emojiName, setEmojiName] = useState("");
  const [emojiUploading, setEmojiUploading] = useState(false);
  const emojiInputRef = useRef<HTMLInputElement>(null);

  const [stickerName, setStickerName] = useState("");
  const [stickerTags, setStickerTags] = useState("");
  const [stickerUploading, setStickerUploading] = useState(false);
  const stickerInputRef = useRef<HTMLInputElement>(null);

  const [deletingEmoji, setDeletingEmoji] = useState<SpaceCustomEmoji | null>(null);
  const [deletingSticker, setDeletingSticker] = useState<SpaceSticker | null>(null);

  useEffect(() => {
    let active = true;
    setLoading(true);
    void Promise.all([
      useSpaceExpressionStore.getState().loadEmoji(space.id, true),
      useSpaceExpressionStore.getState().loadStickers(space.id, true),
    ]).finally(() => {
      if (active) setLoading(false);
    });
    return () => {
      active = false;
    };
  }, [space.id]);

  const handleUploadEmoji = async (file: File) => {
    const cleanName = sanitizeEmojiName(emojiName.trim() || file.name);
    if (cleanName.length < 2) {
      notify({
        message: "Emoji names need at least 2 letters, numbers or underscores.",
        tone: "error",
      });
      return;
    }
    if (file.size > 256 * 1024) {
      notify({ message: "Custom emoji must be 256 KB or smaller.", tone: "error" });
      return;
    }
    setEmojiUploading(true);
    try {
      const created = await spacesAPI.uploadCustomEmoji(space.id, cleanName, file);
      const current = useSpaceExpressionStore.getState().emojiBySpace[space.id] ?? [];
      useSpaceExpressionStore
        .getState()
        .setEmoji(space.id, [...current.filter((item) => item.id !== created.id), created]);
      setEmojiName("");
      notify({ message: `Added :${created.name}:` });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not upload custom emoji.",
        tone: "error",
      });
    } finally {
      setEmojiUploading(false);
    }
  };

  const handleUploadSticker = async (file: File) => {
    const cleanName = (stickerName.trim() || file.name.replace(/\.[^.]+$/, "")).slice(0, 48);
    if (cleanName.length < 2) {
      notify({ message: "Sticker names need at least 2 characters.", tone: "error" });
      return;
    }
    if (file.size > 512 * 1024) {
      notify({ message: "Stickers must be 512 KB or smaller.", tone: "error" });
      return;
    }
    setStickerUploading(true);
    try {
      const created = await spacesAPI.uploadSticker(space.id, cleanName, stickerTags.trim(), file);
      const current = useSpaceExpressionStore.getState().stickersBySpace[space.id] ?? [];
      useSpaceExpressionStore
        .getState()
        .setStickers(space.id, [...current.filter((item) => item.id !== created.id), created]);
      setStickerName("");
      setStickerTags("");
      notify({ message: `Added sticker ${created.name}` });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not upload sticker.",
        tone: "error",
      });
    } finally {
      setStickerUploading(false);
    }
  };

  const confirmDeleteEmoji = async () => {
    if (!deletingEmoji) return;
    const target = deletingEmoji;
    setDeletingEmoji(null);
    try {
      await spacesAPI.deleteCustomEmoji(space.id, target.id);
      const current = useSpaceExpressionStore.getState().emojiBySpace[space.id] ?? [];
      useSpaceExpressionStore.getState().setEmoji(
        space.id,
        current.filter((item) => item.id !== target.id),
      );
      notify({ message: `Removed :${target.name}:` });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not remove emoji.",
        tone: "error",
      });
    }
  };

  const confirmDeleteSticker = async () => {
    if (!deletingSticker) return;
    const target = deletingSticker;
    setDeletingSticker(null);
    try {
      await spacesAPI.deleteSticker(space.id, target.id);
      const current = useSpaceExpressionStore.getState().stickersBySpace[space.id] ?? [];
      useSpaceExpressionStore.getState().setStickers(
        space.id,
        current.filter((item) => item.id !== target.id),
      );
      notify({ message: `Removed sticker ${target.name}` });
    } catch (error) {
      notify({
        message: error instanceof Error ? error.message : "Could not remove sticker.",
        tone: "error",
      });
    }
  };

  return (
    <>
      {bar?.({
        start: (
          <Text as="h2" size="control" weight="semibold" tone="bright">
            Emoji and stickers
          </Text>
        ),
      })}
      <RowGroupStack>
        <SettingsSection
          title="Custom emoji"
          description="Static or animated PNG, GIF or WebP images up to 256 KB. Members can use them with :name: and as reactions."
        >
          <SettingsRow label="Add custom emoji" description={`${customEmoji.length} of 100 used`}>
            <div className="flex items-center gap-2">
              <Field label="Shortcode" className="w-44">
                <Input
                  value={emojiName}
                  onChange={(event) => setEmojiName(event.target.value)}
                  placeholder="party_parrot"
                  maxLength={32}
                />
              </Field>
              <FileInput
                ref={emojiInputRef}
                accept="image/png,image/gif,image/webp"
                aria-label="Choose custom emoji image"
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  event.target.value = "";
                  if (file) void handleUploadEmoji(file);
                }}
              />
              <Button
                type="button"
                variant="secondary"
                icon={Upload}
                disabled={emojiUploading || customEmoji.length >= 100}
                onClick={() => emojiInputRef.current?.click()}
              >
                Upload emoji
              </Button>
            </div>
          </SettingsRow>
          {loading && customEmoji.length === 0 ? (
            <PaneLoading label="Loading custom emoji" inline />
          ) : customEmoji.length === 0 ? (
            <Surface tone="card" radius="md" className="p-4">
              <Text size="meta" tone="muted">
                No custom emoji yet. Upload a PNG, GIF or WebP image to add one.
              </Text>
            </Surface>
          ) : (
            <div className="flex flex-col gap-1">
              {customEmoji.map((item) => (
                <CustomEmojiSettingsRow
                  key={item.id}
                  spaceId={space.id}
                  item={item}
                  onDelete={() => setDeletingEmoji(item)}
                />
              ))}
            </div>
          )}
        </SettingsSection>

        <SettingsSection
          title="Stickers"
          description="Static or animated PNG, GIF or WebP images up to 512 KB. Available in the emoji and stickers picker."
        >
          <SettingsRow label="Add sticker" description={`${stickers.length} of 60 used`}>
            <div className="flex items-center gap-2">
              <Field label="Name" className="w-40">
                <Input
                  value={stickerName}
                  onChange={(event) => setStickerName(event.target.value)}
                  placeholder="Ship it"
                  maxLength={48}
                />
              </Field>
              <Field label="Search tags" className="w-40">
                <Input
                  value={stickerTags}
                  onChange={(event) => setStickerTags(event.target.value)}
                  placeholder="launch, celebrate"
                  maxLength={120}
                />
              </Field>
              <FileInput
                ref={stickerInputRef}
                accept="image/png,image/gif,image/webp"
                aria-label="Choose sticker image"
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  event.target.value = "";
                  if (file) void handleUploadSticker(file);
                }}
              />
              <Button
                type="button"
                variant="secondary"
                icon={Upload}
                disabled={stickerUploading || stickers.length >= 60}
                onClick={() => stickerInputRef.current?.click()}
              >
                Upload sticker
              </Button>
            </div>
          </SettingsRow>
          {loading && stickers.length === 0 ? (
            <PaneLoading label="Loading stickers" inline />
          ) : stickers.length === 0 ? (
            <Surface tone="card" radius="md" className="p-4">
              <Text size="meta" tone="muted">
                No stickers yet. Upload an image to create your first Space sticker.
              </Text>
            </Surface>
          ) : (
            <div className="flex flex-col gap-1">
              {stickers.map((item) => (
                <StickerSettingsRow
                  key={item.id}
                  spaceId={space.id}
                  item={item}
                  onDelete={() => setDeletingSticker(item)}
                />
              ))}
            </div>
          )}
        </SettingsSection>
      </RowGroupStack>

      <ConfirmDeleteDialog
        open={Boolean(deletingEmoji)}
        onOpenChange={(open) => {
          if (!open) setDeletingEmoji(null);
        }}
        title={deletingEmoji ? `Remove :${deletingEmoji.name}:?` : "Remove emoji?"}
        what="Messages that used this emoji will display its name as plain text."
        confirmLabel="Remove"
        onConfirm={() => void confirmDeleteEmoji()}
      />
      <ConfirmDeleteDialog
        open={Boolean(deletingSticker)}
        onOpenChange={(open) => {
          if (!open) setDeletingSticker(null);
        }}
        title={deletingSticker ? `Remove ${deletingSticker.name}?` : "Remove sticker?"}
        what="Existing sticker messages will show the sticker name as plain text."
        confirmLabel="Remove"
        onConfirm={() => void confirmDeleteSticker()}
      />
    </>
  );
}

function CustomEmojiSettingsRow({
  spaceId,
  item,
  onDelete,
}: {
  spaceId: string;
  item: SpaceCustomEmoji;
  onDelete: () => void;
}) {
  const url = useCustomEmojiImageUrl(spaceId, item.id);
  return (
    <ListRow
      leading={
        url ? (
          <img src={url} alt="" className="size-7 object-contain" draggable={false} />
        ) : (
          <Smile aria-hidden="true" />
        )
      }
      label={`:${item.name}:`}
      trailing={
        <div className="flex items-center gap-2">
          {item.animated ? <Badge variant="secondary">Animated</Badge> : null}
          <IconButton label={`Remove :${item.name}:`} onClick={onDelete}>
            <Trash2 />
          </IconButton>
        </div>
      }
    />
  );
}

function StickerSettingsRow({
  spaceId,
  item,
  onDelete,
}: {
  spaceId: string;
  item: SpaceSticker;
  onDelete: () => void;
}) {
  const url = useStickerImageUrl(spaceId, item.id);
  return (
    <ListRow
      leading={
        url ? (
          <img src={url} alt="" className="size-10 rounded-sm object-contain" draggable={false} />
        ) : (
          <Sticker aria-hidden="true" />
        )
      }
      label={item.name}
      description={item.tags || undefined}
      trailing={
        <div className="flex items-center gap-2">
          {item.animated ? <Badge variant="secondary">Animated</Badge> : null}
          <IconButton label={`Remove ${item.name}`} onClick={onDelete}>
            <Trash2 />
          </IconButton>
        </div>
      }
    />
  );
}
