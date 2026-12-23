import { CopyX, History, SquarePlus, Plus, X } from "lucide-react";
import { Fragment, memo, useEffect, useRef, type PointerEvent } from "react";
import {
  FramedBar,
  IconButton,
  MenuItem,
  MenuSeparator,
  SplitHandle,
  SplitPane,
  SplitPanes,
  Surface,
  TabStrip,
  Text,
  type SplitPanesHandle,
} from "@misty/ui";
import { ShortcutText, useShortcutLabel } from "@/features/shortcuts";
import { FilesPane, NO_SLOTS, type PaneSlots } from "./FilesPane";
import { typedPath } from "./browser_parts";
import { PlaceIcon, placeName } from "./PlaceIcon";
import {
  EVEN_SPLIT,
  openTabOf,
  useTabs,
  useTabsStore,
  type FilesSide,
  type FilesTab,
} from "./store/tabs_store";
import { useAlbums } from "./use_albums";
import { usePlacesStore } from "./use_files_places";

const LEAST_SHARE = 25;

function TabRows({ tab, alone }: { tab: FilesTab; alone: boolean }) {
  const tabs = useTabsStore();
  const canReopen = useTabs((state) => state.closed.length > 0);
  const { openTab, closeTab, closeOthers, reopenTab } = tabs.getState();
  return (
    <>
      <MenuItem
        icon={SquarePlus}
        label="New tab"
        shortcut={<ShortcutText commandId="workspace.new_tab" />}
        onSelect={() => openTab()}
      />
      <MenuItem
        icon={History}
        label="Reopen closed tab"
        shortcut={<ShortcutText commandId="workspace.reopen_tab" />}
        disabled={!canReopen}
        onSelect={reopenTab}
      />
      <MenuSeparator />
      <MenuItem
        icon={X}
        label="Close tab"
        shortcut={<ShortcutText commandId="workspace.close_tab" />}
        onSelect={() => void closeTab(tab.id)}
      />
      <MenuItem
        icon={CopyX}
        label="Close other tabs"
        disabled={alone}
        onSelect={() => closeOthers(tab.id)}
      />
    </>
  );
}

/** The pane's tabs. With one tab it is only the folder's name, and only while two panes are open. */
function SideHeader({ side, two, active }: { side: FilesSide; two: boolean; active: boolean }) {
  const tabs = useTabsStore();
  const places = usePlacesStore((state) => state.places);
  const sources = usePlacesStore((state) => state.sourcePlaces);
  const albums = useAlbums((state) => state.albums);
  const inAlbum = side.tabs.some((tab) => tab.place.kind === "album");
  useEffect(() => {
    if (inAlbum && useAlbums.getState().albums === null) useAlbums.getState().load();
  }, [inAlbum]);
  const newTabKeys = useShortcutLabel("workspace.new_tab");
  const { closeSide, closeTab, focusItems, moveTab, openTab, showTab } = tabs.getState();
  const close = two ? (
    <IconButton label="Close pane" onClick={() => closeSide(side.id)}>
      <X />
    </IconButton>
  ) : undefined;

  if (side.tabs.length === 1) {
    if (!two) return null;
    return (
      <FramedBar
        size="tools"
        start={
          <Text size="control" weight="semibold" tone={active ? "bright" : "muted"}>
            {placeName(side.tabs[0].place, places, albums)}
          </Text>
        }
      >
        {close}
      </FramedBar>
    );
  }
  return (
    <TabStrip
      label="Open folders"
      tabs={side.tabs.map((tab) => {
        const name = placeName(tab.place, places, albums);
        return {
          id: tab.id,
          label: name,
          full: typedPath(tab.place) || name,
          icon: <PlaceIcon place={tab.place} places={places} sources={sources} />,
          closeLabel: `Close ${name}`,
          menu: <TabRows tab={tab} alone={side.tabs.length === 1} />,
        };
      })}
      active={side.open}
      onSelect={(id) => showTab(id)}
      onClose={(id) => void closeTab(id)}
      onReorder={moveTab}
      onDragDwell={(id) => {
        showTab(id, { activate: false });
        if (active) focusItems();
      }}
      after={
        <IconButton label="New tab" shortcut={newTabKeys} onClick={() => openTab()}>
          <Plus />
        </IconButton>
      }
      end={close}
    />
  );
}

const SideView = memo(function SideView({
  side,
  label,
  active,
  slots,
  onTransfers,
}: {
  side: FilesSide;
  /** The pane's name while two are open. */
  label?: string;
  active: boolean;
  slots: PaneSlots;
  onTransfers: () => void;
}) {
  const tabs = useTabsStore();
  const tab = openTabOf(side);
  const use = () => tabs.getState().activate(side.id);
  /** A press that leaves the keyboard outside the pane's items, as on a tab, moves it there. */
  const settle = ({ button, ctrlKey, target, currentTarget }: PointerEvent<HTMLElement>) => {
    const pressed = target as Element;
    if (button > 1 || ctrlKey || !currentTarget.contains(pressed)) return;
    const bare = button === 1 || !pressed.closest("button, a, input");
    const away = !currentTarget.contains(document.activeElement);
    if (pressed.closest("[role='tab']") || (bare && away)) tabs.getState().focusItems();
  };
  return (
    <Surface
      as="section"
      tone="page"
      dimmed={!active}
      aria-label={label}
      aria-current={label && active ? "true" : undefined}
      className="flex h-full min-h-0 min-w-0 flex-col overflow-hidden"
      onFocusCapture={use}
      onPointerDownCapture={use}
      onPointerUp={settle}
    >
      <SideHeader side={side} two={label !== undefined} active={active} />
      <div className="min-h-0 flex-1">
        <FilesPane
          key={tab.id}
          pane={tab.pane}
          slots={slots}
          active={active}
          onTransfers={onTransfers}
        />
      </div>
    </Surface>
  );
});

/** One pane of files, or two side by side that the person resizes. */
export function FilesSides({ slots, onTransfers }: { slots: PaneSlots; onTransfers: () => void }) {
  const tabs = useTabsStore();
  const sides = useTabs((state) => state.sides);
  const active = useTabs((state) => state.active);
  const split = useTabs((state) => state.split);
  const group = useRef<SplitPanesHandle>(null);
  const two = sides.length > 1;

  useEffect(() => {
    const shares = group.current?.getLayout();
    if (!two || shares?.length !== 2 || Math.abs(shares[0] - split) < 0.1) return;
    group.current?.setLayout([split, 100 - split]);
  }, [two, split]);

  return (
    <SplitPanes
      ref={group}
      direction="horizontal"
      className="h-full min-h-0 w-full min-w-0"
      onLayout={(shares) => {
        if (shares.length === 2) tabs.getState().setSplit(shares[0]);
      }}
    >
      {sides.map((side, index) => (
        <Fragment key={side.id}>
          {index ? (
            <SplitHandle
              seam
              direction="horizontal"
              label="Resize the panes"
              onDoubleClick={() => group.current?.setLayout([EVEN_SPLIT, EVEN_SPLIT])}
            />
          ) : null}
          <SplitPane
            id={side.id}
            order={index + 1}
            defaultSize={two ? (index ? 100 - split : split) : 100}
            minSize={two ? LEAST_SHARE : 100}
            className="min-h-0 min-w-0"
          >
            <SideView
              side={side}
              label={two ? (index ? "Right pane" : "Left pane") : undefined}
              active={side.id === active}
              slots={side.id === active ? slots : NO_SLOTS}
              onTransfers={onTransfers}
            />
          </SplitPane>
        </Fragment>
      ))}
    </SplitPanes>
  );
}
