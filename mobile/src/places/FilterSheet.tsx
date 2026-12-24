import { BottomSheet, Button, ButtonPair, PropertyChip, Text, TagDot } from "@misty/ui-native";
import { dateOptions, sizeOptions } from "@misty/work/files/size_and_date";
import type { ReactNode } from "react";
import { View } from "react-native";
import { everything, kindFilters, narrows, type Narrowed } from "./file_words";
import type { Tag } from "./kept_items";

type Choice = { narrowed: Narrowed; onNarrowed: (next: Narrowed) => void };

const turned = <Value,>(all: readonly Value[], one: Value) => (all.includes(one) ? all.filter((item) => item !== one) : [...all, one]);

/** What a folder is narrowed to now, each as a chip that lets go of it. */
export function FilterChips({ narrowed, onNarrowed }: Choice) {
  const { kinds, size, date, tags } = narrowed;
  const chip = (label: string, value: string, next: Partial<Narrowed>) => (
    <PropertyChip key={`${label} ${value}`} label={label} value={value} selected onPress={() => onNarrowed({ ...narrowed, ...next })} />
  );
  return (
    <View className="flex-row flex-wrap gap-1.5">
      {kindFilters.filter(({ value }) => kinds.includes(value)).map(({ value, label }) => chip("Kind", label, { kinds: turned(kinds, value) }))}
      {size === "any" ? null : chip("Size", sizeOptions.find(({ value }) => value === size)!.label, { size: "any" })}
      {date === "any" ? null : chip("Date", dateOptions.find(({ value }) => value === date)!.label, { date: "any" })}
      {tags.map((tag) => chip("Tag", tag, { tags: turned(tags, tag) }))}
    </View>
  );
}

function Group({ title, children }: { title: string; children: ReactNode }) {
  return (
    <View className="gap-1.5">
      <Text size="meta" tone="muted" weight="medium" accessibilityRole="header">{title}</Text>
      <View className="flex-row flex-wrap gap-1.5">{children}</View>
    </View>
  );
}

/** Picks which files a folder shows, by kind, size, date and tag. */
export function FilterSheet({ open, onClose, narrowed, onNarrowed, tags, sizes }: Choice & { open: boolean; onClose: () => void; /** The tags that files here have. */ tags: readonly Tag[]; /** The place says how large its files are. */ sizes: boolean }) {
  const set = (next: Partial<Narrowed>) => onNarrowed({ ...narrowed, ...next });
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title="Show only"
      footer={
        <ButtonPair className="px-3 pt-3">
          <Button size="lg" variant="quiet" label="Show all" disabled={!narrows(narrowed)} onPress={() => onNarrowed(everything)} />
          <Button size="lg" variant="primary" label="Done" onPress={onClose} />
        </ButtonPair>
      }
    >
      <View className="gap-4 px-4 py-2">
        <Group title="Kind">
          {kindFilters.map(({ value, label }) => (
            <PropertyChip key={value} label="Kind" value={label} selected={narrowed.kinds.includes(value)} onPress={() => set({ kinds: turned(narrowed.kinds, value) })} />
          ))}
        </Group>
        {sizes ? (
          <Group title="Size">
            {sizeOptions.map(({ value, label }) => (
              <PropertyChip key={value} label="Size" value={label} selected={narrowed.size === value} onPress={() => set({ size: value })} />
            ))}
          </Group>
        ) : null}
        <Group title="Last changed">
          {dateOptions.map(({ value, label }) => (
            <PropertyChip key={value} label="Date" value={label} selected={narrowed.date === value} onPress={() => set({ date: value })} />
          ))}
        </Group>
        {tags.length ? (
          <Group title="Tags">
            {tags.map(({ name, color }) => (
              <PropertyChip key={name} label="Tag" value={name} mark={<TagDot color={color} />} selected={narrowed.tags.includes(name)} onPress={() => set({ tags: turned(narrowed.tags, name) })} />
            ))}
          </Group>
        ) : null}
      </View>
    </BottomSheet>
  );
}
