import { useLayoutEffect, useRef, type ReactNode } from "react";
import { Maximize2, Minimize2, X } from "lucide-react";
import {
  TerminalPaneBar,
  IconButton,
  SplitHandle,
  SplitPane,
  SplitPanes,
  type SplitPanesHandle,
} from "@misty/ui";
import { TerminalView } from "./TerminalView";
import { useTerminalLive } from "./terminal_live";
import { clearPaneTitle } from "./shell_identity";
import type { ShellIdentityActions } from "./ShellIdentityItems";
import type { TerminalPane } from "./terminal_store";
import type { Direction, SplitPath, Tile } from "./tile_layout";

interface Props {
  scope: string;
  node: Tile;
  path?: SplitPath;
  focus: string;
  copyPane: string | null;
  projection?: ReactNode;
  actions?: ShellIdentityActions;
  onCycle?(backward: boolean): void;
  onExitCopyMode(): void;
  zoomed: boolean;
  panes: TerminalPane[];
  onFocus(id: string): void;
  onZoom(id: string): void;
  opening: boolean;
  onSplit(direction: Direction, source: TerminalPane): void;
  onRename(id: string): void;
  onEqualize(): void;
  onClose(id: string): void;
  onResize(path: SplitPath, ratio: number): void;
}

export function TerminalTiles(props: Props) {
  const { node, path = [] } = props;
  const group = useRef<SplitPanesHandle>(null);
  const ratio = "ratio" in node ? node.ratio : undefined;
  useLayoutEffect(() => {
    const handle = group.current;
    if (!handle || ratio === undefined) return;
    const desired = ratio * 100;
    if (Math.abs((handle.getLayout()[0] ?? desired) - desired) > 0.001) {
      handle.setLayout([desired, 100 - desired]);
    }
  }, [ratio]);

  if ("id" in node) {
    const pane = props.panes.find((entry) => entry.id === node.id);
    return pane ? <TilePane {...props} key={pane.id} pane={pane} /> : null;
  }
  return (
    <SplitPanes
      ref={group}
      direction={node.direction}
      className="h-full min-h-0 min-w-0 flex-1 overflow-hidden"
      onLayout={(sizes) => {
        if (sizes.length === 2) props.onResize(path, sizes[0]! / 100);
      }}
    >
      <SplitPane
        order={1}
        defaultSize={100 * node.ratio}
        minSize={10}
        className="h-full min-h-0 min-w-0 overflow-hidden"
      >
        <TerminalTiles {...props} node={node.first} path={[...path, "first"]} />
      </SplitPane>
      <SplitHandle
        direction={node.direction}
        seam
        label="Resize terminal panes"
        onDoubleClick={() => group.current?.setLayout([50, 50])}
      />
      <SplitPane
        order={2}
        defaultSize={100 * (1 - node.ratio)}
        minSize={10}
        className="h-full min-h-0 min-w-0 overflow-hidden"
      >
        <TerminalTiles {...props} node={node.second} path={[...path, "second"]} />
      </SplitPane>
    </SplitPanes>
  );
}

function TilePane({
  scope,
  pane,
  panes,
  focus,
  onFocus,
  onClose,
  onZoom,
  onSplit,
  onRename,
  onEqualize,
  opening,
  zoomed,
  copyPane,
  projection,
  actions,
  onCycle,
  onExitCopyMode,
}: Props & { pane: TerminalPane }) {
  const { id, folder } = pane;
  const live = useTerminalLive((s) => s.byId[id]);
  const name = live?.customLabel || live?.title || live?.agent || `Pane ${panes.indexOf(pane) + 1}`;
  const focused = id === focus;
  const focusTerminal = (target: EventTarget) => {
    if (!focused && target instanceof Element && target.closest(".terminal-view")) onFocus(id);
  };
  return (
    <div
      role="group"
      aria-label={name}
      data-terminal-pane={id}
      data-focused={focused || undefined}
      onFocusCapture={(event) => focusTerminal(event.target)}
      onPointerDownCapture={(event) => focusTerminal(event.target)}
      className="flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden"
    >
      {panes.length > 1 ? (
        <TerminalPaneBar
          title={name}
          state={live?.state}
          focused={focused}
          onFocusPane={() => onFocus(id)}
        >
          <IconButton
            label={zoomed ? "Restore panes" : "Zoom pane"}
            shortcut={focused && !copyPane ? "Ctrl+B Z" : undefined}
            onClick={() => onZoom(id)}
          >
            {zoomed ? <Minimize2 /> : <Maximize2 />}
          </IconButton>
          <IconButton
            label="Close pane"
            shortcut={focused && !copyPane ? "Ctrl+B X" : undefined}
            onClick={() => onClose(id)}
          >
            <X />
          </IconButton>
        </TerminalPaneBar>
      ) : null}
      <TerminalView
        id={id}
        cwd={folder}
        attachOnly
        modeScope={scope}
        focused={focused}
        copyMode={id === copyPane}
        projection={focused ? projection : null}
        onExitCopyMode={onExitCopyMode}
        paneActions={{
          ...(focused ? actions : {}),
          clearTitle: live?.customLabel ? () => clearPaneTitle(scope, id) : undefined,
          cycle: onCycle,
          busy: opening,
          split: (direction) => onSplit(direction, pane),
          zoomed,
          zoom: panes.length > 1 ? () => onZoom(id) : undefined,
          equalize: panes.length > 1 && !zoomed ? onEqualize : undefined,
          rename: () => onRename(id),
        }}
        onCloseTab={() => onClose(id)}
      />
    </div>
  );
}
