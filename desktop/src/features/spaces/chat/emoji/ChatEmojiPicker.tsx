import { useCallback, useMemo, useRef, useState, type ReactElement, type ReactNode } from "react";
import { Clock } from "lucide-react";
import { EmojiPicker, type EmojiChoice, type EmojiSection } from "@misty/ui";
import { emojiCategories } from "./emoji_categories";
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
} from "./emoji_data";

const EMPTY_SECTIONS: EmojiSection[] = [];
const EMPTY_FREQUENT: string[] = [];

export function ChatEmojiPicker(props: {
  children?: ReactElement;
  anchor?: ReactNode;
  open?: boolean;
  onOpenChange?(open: boolean): void;
  onSelect(emoji: string): void;
  side?: "top" | "right" | "bottom" | "left";
  align?: "start" | "center" | "end";
}) {
  const { onOpenChange } = props;
  const [localOpen, setLocalOpen] = useState(false);
  const controlled = props.open !== undefined;
  const isOpen = controlled ? props.open! : localOpen;
  const handleOpenChange = useCallback(
    (next: boolean) => {
      if (!controlled) setLocalOpen(next);
      onOpenChange?.(next);
    },
    [controlled, onOpenChange],
  );
  const all = useEmojiData(isOpen);
  const frequent = useFrequentEmoji((state) => (isOpen ? state.value : EMPTY_FREQUENT));
  const tone = useSkinTone((state) => (isOpen ? state.value : 0));
  const setTone = useSkinTone((state) => state.set);
  // The row stays as it was when the picker opened, so nothing moves under the pointer.
  const pinned = useRef<string[] | null>(null);
  if (!isOpen) pinned.current = null;
  else pinned.current ??= frequent;
  const choice = useCallback(
    (emoji: ChatEmoji): EmojiChoice => ({
      emoji: withSkinTone(emoji, tone),
      name: emojiName(emoji),
    }),
    [tone],
  );
  const sections = useMemo<EmojiSection[]>(() => {
    if (!isOpen || !all) return EMPTY_SECTIONS;
    const recent = (pinned.current ?? EMPTY_FREQUENT)
      .map((emoji) => findEmoji(all, emoji))
      .filter((emoji): emoji is ChatEmoji => Boolean(emoji));
    const out: EmojiSection[] = [];
    if (recent.length)
      out.push({ id: "frequent", title: "Used lately", icon: Clock, emojis: recent.map(choice) });
    return [...out, ...emojiCategories(all, tone)];
  }, [all, choice, isOpen, tone]);
  const search = useCallback(
    (query: string) => (all ? searchEmoji(all, query, frequent).slice(0, 120).map(choice) : []),
    [all, frequent, choice],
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
      onPick={(emoji) => {
        rememberEmoji(emoji);
        props.onSelect(emoji);
      }}
    >
      {props.children}
    </EmojiPicker>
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
