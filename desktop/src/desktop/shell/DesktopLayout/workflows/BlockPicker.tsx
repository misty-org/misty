import {
  CommandPalette,
  CommandPaletteGroup,
  CommandPaletteInput,
  CommandPaletteItem,
  CommandPaletteList,
  Dialog,
  DialogContent,
  DialogTitle,
  OverflowFadeText,
  Separator,
} from "@misty-ui/desktop";
import { kindGroups, useBlockKinds, type KindRow } from "./BlockKinds";

/** Adds a block by typing its name. `after` leaves out what can't stand after another block. */
export function BlockPicker({
  after,
  onPick,
  onClose,
}: {
  after?: boolean;
  onPick(kind: KindRow): void;
  onClose(): void;
}) {
  const { kinds } = useBlockKinds();
  const groups = kindGroups
    .filter((group) => !after || group !== "triggers")
    .map((group) => ({
      group,
      own: kinds.filter((kind) => kind.group === group && !(after && kind.type === "note")),
    }));
  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : onClose())}>
      <DialogContent placement="top" aria-describedby={undefined}>
        <DialogTitle className="sr-only">Add a block</DialogTitle>
        <CommandPalette loop>
          <CommandPaletteInput placeholder="Add a block…" autoFocus className="px-5 pt-5 pb-4" />
          <Separator />
          <CommandPaletteList className="max-h-96 px-2 pt-1.5 pb-2">
            {groups.map(({ group, own }) => (
              <CommandPaletteGroup key={group}>
                {own.map((kind) => (
                  <CommandPaletteItem
                    key={kind.type}
                    value={kind.type}
                    keywords={[kind.name, kind.description]}
                    onSelect={() => {
                      onClose();
                      onPick(kind);
                    }}
                  >
                    {kind.icon}
                    <OverflowFadeText className="flex-1">{kind.name}</OverflowFadeText>
                  </CommandPaletteItem>
                ))}
              </CommandPaletteGroup>
            ))}
          </CommandPaletteList>
        </CommandPalette>
      </DialogContent>
    </Dialog>
  );
}
