import { useEffect, useMemo, useState } from "react";
import { create } from "zustand";
import { switchSpaceWindow } from "@/features/app-windows";
import {
  GlobalCreateSpaceDialog,
  SpaceAvatar,
  useWindowSpace,
  type Space,
} from "@/features/spaces";
import { useShortcutHandler, useShortcutLabel } from "@/features/shortcuts";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import {
  AddAppTile,
  AppLauncher,
  CountMark,
  DropdownMenuSeparator,
  IndicatorDot,
  MenuItem,
  spaceIcons,
  SpaceTile,
  StateMark,
} from "@misty/ui";
import { useAttentionCounts, type PlaceMark } from "./attention";
import { useSharedSpaces } from "./place_store";

const menuSpaces = 5;

export const useSpaceSwitcher = create<{ open: boolean; setOpen(open: boolean): void }>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

const useRecentSpaces = createDeviceSetting<string[]>({
  scope: "sidebar-recent-spaces",
  defaults: [],
  normalize: (stored) =>
    Array.isArray(stored) ? stored.filter((id): id is string => typeof id === "string") : [],
});

function useOpenSharedId(): string | undefined {
  const space = useWindowSpace();
  return space && !space.is_default ? space.id : undefined;
}

function useTrackRecentSpace() {
  const openId = useOpenSharedId();
  useEffect(() => void useRecentSpaces.getState().load(), []);
  useEffect(() => {
    if (!openId) return;
    useRecentSpaces.getState().set((recent) => {
      if (recent[0] === openId) return recent;
      return [openId, ...recent.filter((id) => id !== openId)].slice(0, 20);
    });
  }, [openId]);
}

function useOtherSpaces(): Space[] {
  const shared = useSharedSpaces();
  const openId = useOpenSharedId();
  const recent = useRecentSpaces((state) => state.value);
  return useMemo(() => {
    const rank = (space: Space) => {
      const at = recent.indexOf(space.id);
      return at < 0 ? recent.length : at;
    };
    return shared
      .filter((space) => space.id !== openId)
      .map((space, index) => ({ space, index }))
      .sort((a, b) => rank(a.space) - rank(b.space) || a.index - b.index)
      .map(({ space }) => space);
  }, [shared, openId, recent]);
}

function combine(marks: (PlaceMark | undefined)[]): PlaceMark {
  return marks.reduce<PlaceMark>(
    (all, mark) => ({
      count: all.count + (mark?.count ?? 0),
      state: all.state === "waiting" ? "waiting" : (mark?.state ?? all.state),
    }),
    { count: 0 },
  );
}

export function useOtherSpacesMark(): PlaceMark {
  const others = useOtherSpaces();
  const counts = useAttentionCounts();
  return combine(others.map((space) => counts.bySpace.get(space.id)));
}

export function SpacePictureMark({ mark }: { mark: PlaceMark }) {
  if (mark.count) return <IndicatorDot count={mark.count} ring="chrome" />;
  if (mark.state) return <IndicatorDot state={mark.state} ring="chrome" />;
  return null;
}

function RowMark({ mark }: { mark?: PlaceMark }) {
  if (mark?.count) return <CountMark count={mark.count} label={`${mark.count} unread`} />;
  if (mark?.state) return <StateMark kind={mark.state} />;
  return null;
}

export function SpaceSwitchItems() {
  const others = useOtherSpaces();
  const counts = useAttentionCounts();
  const allKeys = useShortcutLabel("app.switch_space");
  const shown = others.slice(0, menuSpaces);
  const openAll = () => window.setTimeout(() => useSpaceSwitcher.getState().setOpen(true), 0);
  return (
    <>
      <DropdownMenuSeparator />
      {shown.map((space) => (
        <MenuItem
          key={space.id}
          icon={
            <SpaceAvatar
              space={space}
              className="size-6 rounded-md"
              fallbackClassName="text-micro font-semibold"
            />
          }
          label={space.name}
          count={<RowMark mark={counts.bySpace.get(space.id)} />}
          onSelect={() => switchSpaceWindow(space.id, false)}
        />
      ))}
      <MenuItem
        icon={spaceIcons.space}
        label="All Spaces"
        shortcut={allKeys || undefined}
        onSelect={openAll}
      />
    </>
  );
}

export function SpaceSwitcher() {
  const open = useSpaceSwitcher((state) => state.open);
  const setOpen = useSpaceSwitcher((state) => state.setOpen);
  const shared = useSharedSpaces();
  const openId = useOpenSharedId();
  const counts = useAttentionCounts();
  const [query, setQuery] = useState("");
  useTrackRecentSpace();
  useShortcutHandler("app.switch_space", () => setOpen(!useSpaceSwitcher.getState().open));
  const words = query.trim().toLocaleLowerCase();
  const tiles = shared.filter((space) => !words || space.name.toLocaleLowerCase().includes(words));
  const close = () => {
    setOpen(false);
    setQuery("");
  };
  const pick = (space: Space) => {
    close();
    if (space.id !== openId) switchSpaceWindow(space.id, false);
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
                  <SpaceAvatar space={space} className="size-14" fallbackClassName="text-title" />
                }
                label={space.name}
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
