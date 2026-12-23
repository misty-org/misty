import { BottomSheet, Button, ButtonPair, PropertyChip } from "@misty/ui-native";
import { View } from "react-native";
import { kindFilters, type KindFilter } from "./file_words";

type Kinds = { kinds: readonly KindFilter[]; onKinds: (kinds: KindFilter[]) => void };

/** The kinds that can be picked, or with `only` just those that are. */
export function KindChips({ kinds, onKinds, only }: Kinds & { only?: boolean }) {
  return (
    <View className="flex-row flex-wrap gap-1.5">
      {kindFilters
        .filter(({ value }) => !only || kinds.includes(value))
        .map(({ value, label }) => {
          const selected = kinds.includes(value);
          return (
            <PropertyChip
              key={value}
              label="Kind"
              value={label}
              selected={selected}
              onPress={() => onKinds(selected ? kinds.filter((kind) => kind !== value) : [...kinds, value])}
            />
          );
        })}
    </View>
  );
}

/** Picks which kinds of files a folder shows. */
export function KindSheet({ open, onClose, ...choice }: Kinds & { open: boolean; onClose: () => void }) {
  return (
    <BottomSheet
      open={open}
      onClose={onClose}
      title="Show only"
      footer={
        <ButtonPair className="px-3 pt-3">
          <Button size="lg" variant="quiet" label="Show all" disabled={!choice.kinds.length} onPress={() => choice.onKinds([])} />
          <Button size="lg" variant="primary" label="Done" onPress={onClose} />
        </ButtonPair>
      }
    >
      <View className="px-4 py-2">
        <KindChips {...choice} />
      </View>
    </BottomSheet>
  );
}
