import { MenuRadioGroup, MenuRadioItem, TagDot, tagToneName } from "@misty-ui/desktop";
import { tagToneNumbers } from "@misty-ui/shared/tasks";

/** The rows of a menu that picks a color. `ownColor` is what an item has without one of its own. */
export function ColorChoices({
  color,
  ownColor,
  onPick,
}: {
  /** The one that is picked, or -1 when several items differ. */
  color: number;
  ownColor?: number;
  onPick(color: number): void;
}) {
  return (
    <MenuRadioGroup value={String(color)} onValueChange={(value) => onPick(Number(value))}>
      {ownColor === undefined ? null : (
        <MenuRadioItem
          value="0"
          icon={<TagDot shape="square" hollow color={ownColor} label="Color of its calendar" />}
          label="As its calendar"
        />
      )}
      {tagToneNumbers.map((tone) => (
        <MenuRadioItem
          key={tone}
          value={String(tone)}
          icon={<TagDot shape="square" color={tone} label={tagToneName(tone)} />}
          label={tagToneName(tone)}
        />
      ))}
    </MenuRadioGroup>
  );
}
