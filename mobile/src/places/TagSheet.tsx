import { BottomSheet, Button, ButtonPair, cn, OptionRow, Press, TagDot, TextField } from "@misty/ui-native";
import { useState } from "react";
import { View } from "react-native";
import { titleFor } from "./file_words";
import { allTags, label, tagColors, tagsOf, useKept } from "./kept_items";
import type { PhoneFile } from "./source";

/** Gives files their tags, or takes them off. Tags stay on this phone. */
export function TagSheet({ open, onClose, placeId, files }: { open: boolean; onClose: () => void; placeId: string; files: readonly PhoneFile[] }) {
  const tagged = useKept((state) => state.tagged);
  const [name, setName] = useState("");
  const [color, setColor] = useState(tagColors[4]!.color);
  const used = allTags({ tagged });
  const offered = [...tagColors.filter((tag) => !used.some((one) => one.name === tag.name)), ...used];
  const has = (tag: string) => files.every((file) => tagsOf({ tagged }, placeId, file.path).some((one) => one.name === tag));
  const wanted = name.trim();
  const add = () => {
    if (!wanted) return;
    const known = offered.find((tag) => tag.name.toLowerCase() === wanted.toLowerCase());
    label(placeId, files, known ?? { name: wanted, color }, true);
    setName("");
  };
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title={`Tags for ${titleFor(files)}`}
      footer={
        <ButtonPair className="px-3 pt-3">
          <Button size="lg" variant="quiet" label="Add tag" disabled={!wanted} onPress={add} />
          <Button size="lg" variant="primary" label="Done" onPress={() => (add(), onClose())} />
        </ButtonPair>
      }
    >
      <View className="gap-0.5">
        {offered.map((tag) => (
          <OptionRow key={tag.name} many label={tag.name} mark={<TagDot color={tag.color} />} selected={has(tag.name)} onPress={() => label(placeId, files, tag, !has(tag.name))} />
        ))}
      </View>
      <View className="gap-1 px-3 pt-2">
        <TextField label="New tag" value={name} onChangeText={setName} onSubmitEditing={add} submitBehavior="submit" returnKeyType="done" />
        {wanted ? (
          <View accessibilityRole="radiogroup" accessibilityLabel="Color" className="flex-row flex-wrap">
            {tagColors.map((tag) => (
              <Press
                key={tag.color}
                accessibilityRole="radio"
                accessibilityLabel={tag.name}
                accessibilityState={{ checked: color === tag.color }}
                wash="rounded-lg bg-control-hover"
                className="size-11 items-center justify-center rounded-lg"
                onPress={() => setColor(tag.color)}
              >
                <View className={cn("size-6 items-center justify-center rounded-full border", color === tag.color ? "border-cream-bright" : "border-transparent")}>
                  <TagDot color={tag.color} className="size-4" />
                </View>
              </Press>
            ))}
          </View>
        ) : null}
      </View>
    </BottomSheet>
  );
}
