import { useState } from "react";
import { create } from "zustand";
import { switchSpaceWindow } from "@/features/app-windows";
import {
  GlobalCreateSpaceDialog,
  SpaceAvatar,
  useSpacesStore,
  useWindowSpace,
  type Space,
} from "@/features/spaces";
import { useShortcutHandler } from "@/features/shortcuts";
import { AddAppTile, MistyMark, AppLauncher, SpaceTile } from "@misty/ui";
import { useAttentionCounts } from "./attention";

export const useSpaceSwitcher = create<{ open: boolean; setOpen(open: boolean): void }>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

export function SpaceSwitcher() {
  const open = useSpaceSwitcher((state) => state.open);
  const setOpen = useSpaceSwitcher((state) => state.setOpen);
  const spaces = useSpacesStore((state) => state.spaces);
  const openId = useWindowSpace()?.id;
  const counts = useAttentionCounts();
  const [query, setQuery] = useState("");
  useShortcutHandler("app.switch_space", () => setOpen(!useSpaceSwitcher.getState().open));
  const words = query.trim().toLocaleLowerCase();
  const tiles = spaces.filter(
    (space) =>
      !words || (space.is_personal ? "Home" : space.name).toLocaleLowerCase().includes(words),
  );
  const close = () => {
    setOpen(false);
    setQuery("");
  };
  const pick = (space: Space) => {
    close();
    if (space.id !== openId) switchSpaceWindow(space.id);
  };
  return (
    <GlobalCreateSpaceDialog>
      {(createSpace) => (
        <AppLauncher
          label="Spaces"
          emptyLabel="No Spaces match"
          open={open}
          onOpenChange={(next) => (next ? setOpen(true) : close())}
          query={query}
          onQueryChange={setQuery}
          onSubmit={() => {
            const first = tiles[0];
            if (first) pick(first);
          }}
          empty={!tiles.length && Boolean(words)}
        >
          {tiles.map((space) => {
            const mark = counts.bySpace.get(space.id);
            return (
              <SpaceTile
                key={space.id}
                mark={
                  space.is_personal ? (
                    <MistyMark className="size-9" />
                  ) : (
                    <SpaceAvatar space={space} className="size-14" fallbackClassName="text-title" />
                  )
                }
                label={space.is_personal ? "Home" : space.name}
                count={mark?.count}
                state={mark?.state}
                selected={space.id === openId}
                onClick={() => pick(space)}
              />
            );
          })}
          {words ? null : (
            <AddAppTile
              label="New Space"
              onClick={() => {
                close();
                createSpace();
              }}
            />
          )}
        </AppLauncher>
      )}
    </GlobalCreateSpaceDialog>
  );
}
