import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactElement,
  type ReactNode,
} from "react";
import { Clock, Smile, Star, Sticker } from "lucide-react";
import {
  Button,
  EmojiPicker,
  PickerSearch,
  Pressable,
  Text,
  type EmojiChoice,
  type EmojiSection,
} from "@misty-ui/desktop";
import type { SpaceSticker } from "@misty/live/spaces/expressionApi";
import { emojiCategories } from "./emojiCategories";
import {
  emojiName,
  findEmoji,
  rememberEmoji,
  searchEmoji,
  skinToneLabels,
  skinToneModifiers,
  useEmojiData,
  useFrequentEmoji,
  useSkinTone,
  withSkinTone,
  type ChatEmoji,
} from "./emojiData";
import {
  useFavoriteEmoji,
  useSpaceCustomEmoji,
  useSpaceExpressionStore,
  useSpaceStickers,
  useStickerImageUrl,
} from "./spaceExpressionStore";

const EMPTY_SECTIONS: EmojiSection[] = [];
const EMPTY_FREQUENT: string[] = [];

export function ChatEmojiPicker(props: {
  children?: ReactElement;
  anchor?: ReactNode;
  open?: boolean;
  onOpenChange?(open: boolean): void;
  onSelect(emoji: string): void;
  spaceId?: string;
  mode?: "reaction" | "insert";
  onPickSticker?(sticker: SpaceSticker): void;
  extraTab?: { id: string; label: string; panel: ReactNode };
  side?: "top" | "right" | "bottom" | "left";
  align?: "start" | "center" | "end";
}) {
  const { onOpenChange, spaceId, mode = "reaction", onPickSticker, extraTab } = props;
  const [localOpen, setLocalOpen] = useState(false);
  const [activeTab, setActiveTab] = useState<string>("emoji");
  const [stickerQuery, setStickerQuery] = useState("");
  const controlled = props.open !== undefined;
  const isOpen = controlled ? props.open! : localOpen;
  const handleOpenChange = useCallback(
    (next: boolean) => {
      if (!controlled) setLocalOpen(next);
      if (!next) {
        setActiveTab("emoji");
        setStickerQuery("");
      }
      onOpenChange?.(next);
    },
    [controlled, onOpenChange],
  );
  const all = useEmojiData(isOpen);
  const frequent = useFrequentEmoji((state) => (isOpen ? state.value : EMPTY_FREQUENT));
  const tone = useSkinTone((state) => (isOpen ? state.value : 0));
  const setTone = useSkinTone((state) => state.set);
  const customEmoji = useSpaceCustomEmoji(isOpen ? spaceId : undefined);
  const stickers = useSpaceStickers(isOpen && onPickSticker ? spaceId : undefined);
  const imageUrls = useSpaceExpressionStore((state) => state.imageUrls);
  const { favorites, toggleFavorite } = useFavoriteEmoji();

  useEffect(() => {
    if (!isOpen || !spaceId || customEmoji.length === 0) return;
    const store = useSpaceExpressionStore.getState();
    for (const item of customEmoji) {
      store.ensureEmojiUrl(spaceId, item.id);
    }
  }, [isOpen, spaceId, customEmoji]);

  // The row stays as it was when the picker opened, so nothing moves under the pointer.
  const pinned = useRef<string[] | null>(null);
  if (!isOpen) pinned.current = null;
  else pinned.current ??= frequent;

  const customById = useMemo(
    () => new Map(customEmoji.map((item) => [item.id, item])),
    [customEmoji],
  );

  const choice = useCallback(
    (emoji: ChatEmoji): EmojiChoice => ({
      emoji: withSkinTone(emoji, tone),
      name: emojiName(emoji),
    }),
    [tone],
  );

  const customChoice = useCallback(
    (item: (typeof customEmoji)[number]): EmojiChoice => ({
      emoji: `ce:${item.id}`,
      name: `:${item.name}:`,
      imageUrl: spaceId ? imageUrls[`emoji:${spaceId}:${item.id}`] : undefined,
    }),
    [imageUrls, spaceId],
  );

  const sections = useMemo<EmojiSection[]>(() => {
    if (!isOpen || !all) return EMPTY_SECTIONS;
    const out: EmojiSection[] = [];
    if (favorites.length > 0) {
      const favChoices: EmojiChoice[] = [];
      for (const fav of favorites) {
        if (fav.startsWith("ce:")) {
          const item = customById.get(fav.slice(3));
          if (item) favChoices.push(customChoice(item));
        } else {
          const found = findEmoji(all, fav);
          if (found) favChoices.push(choice(found));
          else favChoices.push({ emoji: fav, name: fav });
        }
      }
      if (favChoices.length > 0) {
        out.push({ id: "favorites", title: "Favourites", icon: Star, emojis: favChoices });
      }
    }
    if (customEmoji.length > 0) {
      out.push({
        id: "space-custom",
        title: "Space emoji",
        icon: Smile,
        emojis: customEmoji.map(customChoice),
      });
    }
    const recent = (pinned.current ?? EMPTY_FREQUENT)
      .map((emoji) => findEmoji(all, emoji))
      .filter((emoji): emoji is ChatEmoji => Boolean(emoji));
    if (recent.length)
      out.push({ id: "frequent", title: "Used lately", icon: Clock, emojis: recent.map(choice) });
    return [...out, ...emojiCategories(all, tone)];
  }, [all, choice, customById, customChoice, customEmoji, favorites, isOpen, tone]);

  const search = useCallback(
    (query: string) => {
      const needle = query.trim().toLowerCase();
      const customMatches = customEmoji
        .filter((item) => item.name.toLowerCase().includes(needle))
        .map(customChoice);
      const standardMatches = all
        ? searchEmoji(all, query, frequent).slice(0, 120).map(choice)
        : [];
      return [...customMatches, ...standardMatches].slice(0, 120);
    },
    [all, choice, customChoice, customEmoji, frequent],
  );

  const skinTones = useMemo(
    () => ({
      options: skinToneLabels.map((label, index) => ({
        label,
        sample: `👋${skinToneModifiers[index]}`,
      })),
      value: tone,
      onChange: (value: number) => setTone(value),
    }),
    [setTone, tone],
  );

  const favoriteSet = useMemo(() => new Set(favorites), [favorites]);
  const hasTabs = Boolean(onPickSticker || extraTab);

  const filteredStickers = useMemo(() => {
    const q = stickerQuery.trim().toLowerCase();
    if (!q) return stickers;
    return stickers.filter(
      (item) => item.name.toLowerCase().includes(q) || (item.tags ?? "").toLowerCase().includes(q),
    );
  }, [stickerQuery, stickers]);

  const extraHeader = hasTabs ? (
    <div className="flex shrink-0 items-center gap-1 border-b border-edge-faint px-2 py-1.5">
      <Button
        type="button"
        variant={activeTab === "emoji" ? "secondary" : "quiet"}
        onClick={() => setActiveTab("emoji")}
      >
        Emoji
      </Button>
      {onPickSticker ? (
        <Button
          type="button"
          variant={activeTab === "stickers" ? "secondary" : "quiet"}
          icon={Sticker}
          onClick={() => setActiveTab("stickers")}
        >
          Stickers
        </Button>
      ) : null}
      {extraTab ? (
        <Button
          type="button"
          variant={activeTab === extraTab.id ? "secondary" : "quiet"}
          onClick={() => setActiveTab(extraTab.id)}
        >
          {extraTab.label}
        </Button>
      ) : null}
    </div>
  ) : undefined;

  const extraPanel =
    activeTab === "stickers" && onPickSticker && spaceId ? (
      <div className="flex min-h-0 flex-1 flex-col">
        <PickerSearch
          autoFocus
          aria-label="Search stickers"
          placeholder="Search stickers"
          value={stickerQuery}
          onChange={(event) => setStickerQuery(event.target.value)}
        />
        <div className="misty-scrollbar min-h-0 flex-1 overflow-y-auto px-3 py-2">
          {filteredStickers.length === 0 ? (
            <div className="flex h-full flex-col items-center justify-center gap-1 text-center">
              <Text size="meta" tone="muted">
                {stickers.length === 0 ? "No stickers in this Space yet." : "No matching stickers."}
              </Text>
              {stickers.length === 0 ? (
                <Text size="caption" tone="muted">
                  Add stickers in Space preferences under Emoji and stickers.
                </Text>
              ) : null}
            </div>
          ) : (
            <div className="grid grid-cols-3 gap-2">
              {filteredStickers.map((sticker) => (
                <StickerPickerTile
                  key={sticker.id}
                  spaceId={spaceId}
                  sticker={sticker}
                  onPick={() => {
                    onPickSticker(sticker);
                    handleOpenChange(false);
                  }}
                />
              ))}
            </div>
          )}
        </div>
      </div>
    ) : extraTab && activeTab === extraTab.id ? (
      extraTab.panel
    ) : undefined;

  return (
    <EmojiPicker
      open={isOpen}
      onOpenChange={handleOpenChange}
      anchor={props.anchor}
      side={props.side}
      align={props.align}
      sections={sections}
      search={search}
      skinTones={skinTones}
      isFavorite={(emoji) => favoriteSet.has(emoji)}
      onToggleFavorite={toggleFavorite}
      extraHeader={extraHeader}
      extraPanel={extraPanel}
      onPick={(emoji) => {
        rememberEmoji(emoji);
        if (mode === "insert" && emoji.startsWith("ce:")) {
          const item = customById.get(emoji.slice(3));
          if (item) {
            props.onSelect(`:${item.name}:`);
            return;
          }
        }
        props.onSelect(emoji);
      }}
    >
      {props.children}
    </EmojiPicker>
  );
}

function StickerPickerTile({
  spaceId,
  sticker,
  onPick,
}: {
  spaceId: string;
  sticker: SpaceSticker;
  onPick: () => void;
}) {
  const url = useStickerImageUrl(spaceId, sticker.id);
  return (
    <Pressable
      type="button"
      wash="control"
      aria-label={sticker.name}
      onClick={onPick}
      className="flex flex-col items-center gap-1 rounded-md p-2"
    >
      {url ? (
        <img src={url} alt={sticker.name} className="size-20 object-contain" draggable={false} />
      ) : (
        <div className="flex size-20 items-center justify-center rounded-md bg-row-hover">
          <Sticker aria-hidden="true" />
        </div>
      )}
      <Text size="caption" tone="muted" className="max-w-full">
        {sticker.name}
      </Text>
    </Pressable>
  );
}

export function isJumbo(text: string): boolean {
  const trimmed = text.trim();
  if (!trimmed || trimmed.length > 60) return false;
  const stripped = trimmed.replace(/\s+/g, "");
  if (!/^(?:\p{Extended_Pictographic}|\p{Emoji_Component}|️|‍)+$/u.test(stripped)) return false;
  const segments = [
    ...new Intl.Segmenter(undefined, { granularity: "grapheme" }).segment(stripped),
  ];
  return segments.length > 0 && segments.length <= 27 && !/^[\d#*]+$/.test(stripped);
}
