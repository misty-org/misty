import {
  emojiCategoryLabels,
  emojiName,
  findEmoji,
  searchEmoji,
  skinToneLabels,
  skinToneModifiers,
  withSkinTone,
  type EmojiCategoryKey,
  type EmojiData,
} from "@misty/core/emoji/emojiCatalog";
import { loadEmojiData } from "@misty/core/emoji/loadEmoji";
import { EmojiPanel, PaneLoading, type EmojiSection } from "@misty-ui/mobile";
import {
  Bike,
  Clock,
  Flag,
  Gamepad2,
  Heart,
  Leaf,
  Lightbulb,
  Smile,
  Utensils,
  type LucideIcon,
} from "lucide-react-native";
import { useCallback, useEffect, useMemo, useState } from "react";
import { reasonOf } from "@/state/reason";
import { useEmojiUse } from "@/state/emojiStore";

const icons: Record<EmojiCategoryKey, LucideIcon> = {
  people: Smile,
  nature: Leaf,
  food: Utensils,
  activity: Gamepad2,
  travel: Bike,
  objects: Lightbulb,
  symbols: Heart,
  flags: Flag,
};

const tones = skinToneLabels.map((label, at) => ({ label, sample: `👋${skinToneModifiers[at]}` }));

/** Every emoji, with the ones used lately first. */
export function EmojiChoice({ onPick }: { onPick: (emoji: string) => void }) {
  const [all, setAll] = useState<EmojiData>();
  const [problem, setProblem] = useState<string>();
  const { tone, note, setTone } = useEmojiUse();
  // The order stays as it was when this opened.
  const [lately] = useState(() => useEmojiUse.getState().lately);
  const load = useCallback(() => {
    setProblem(undefined);
    loadEmojiData().then(setAll, (error: unknown) => setProblem(reasonOf(error)));
  }, []);
  useEffect(load, [load]);
  const sections = useMemo((): EmojiSection[] => {
    if (!all) return [];
    const used = lately.map((emoji) => ({
      emoji,
      name: emojiName(findEmoji(all, emoji) ?? { names: [], surrogates: emoji }) || emoji,
    }));
    return [
      ...(used.length ? [{ id: "lately", title: "Used lately", icon: Clock, emojis: used }] : []),
      ...(Object.keys(emojiCategoryLabels) as EmojiCategoryKey[]).map((id) => ({
        id,
        title: emojiCategoryLabels[id],
        icon: icons[id],
        emojis: (all[id] ?? []).map((emoji) => ({
          emoji: withSkinTone(emoji, tone),
          name: emojiName(emoji),
        })),
      })),
    ];
  }, [all, lately, tone]);
  const search = useCallback(
    (query: string) =>
      all
        ? searchEmoji(all, query, lately).map((emoji) => ({
            emoji: withSkinTone(emoji, tone),
            name: emojiName(emoji),
          }))
        : [],
    [all, lately, tone],
  );
  if (!all) return <PaneLoading label="Loading emoji" problem={problem} onRetry={load} />;
  return (
    <EmojiPanel
      sections={sections}
      search={search}
      skinTones={{ options: tones, value: tone, onChange: setTone }}
      onPick={(emoji) => {
        note(emoji);
        onPick(emoji);
      }}
    />
  );
}
