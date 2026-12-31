import { useEffect } from "react";
import { X } from "lucide-react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import {
  dockLeaves,
  liftPanePresentation,
  paneViewLabel,
  setBrowserWebviewsSuspended,
  useDockingMode,
  useWorkspaceStore,
  type WorkspacePane,
} from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { Button, cn, Surface, Text, usePointerDrag } from "@misty-ui/desktop";

const openPopup = ["menu", "dialog", "alertdialog", "listbox"]
  .map((role) => `[role="${role}"][data-state="open"]`)
  .join();

/** Runs docking mode for the window. It ends on Escape, and when another page (`page`) opens. */
export function DockingMode({ page }: { page: string | null | undefined }) {
  const on = useDockingMode((state) => state.on);

  useEffect(() => () => useDockingMode.getState().stop(), [page]);

  useEffect(() => {
    if (!on) return;
    // Web pages are drawn over Misty's own page, so they would cover the places to drop on.
    setBrowserWebviewsSuspended(true, "docking-mode");
    if (hasTauriInternals())
      void getCurrentWebview()
        .setFocus()
        .catch(() => undefined);
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      // Escape first ends a drag or closes what is open over the page.
      if (document.documentElement.dataset.pointerDragging) return;
      if (document.querySelector(openPopup)) return;
      event.preventDefault();
      event.stopPropagation();
      useDockingMode.getState().stop();
    };
    window.addEventListener("keydown", onKeyDown, true);
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      setBrowserWebviewsSuspended(false, "docking-mode");
    };
  }, [on]);

  return on ? (
    <div role="status" className="sr-only">
      Pages are locked. Drag tabs to split or join panes. Escape finishes.
    </div>
  ) : null;
}

function coverWords(pane: WorkspacePane, panes: number): [title: string, hint: string] {
  if (!pane.views.some((view) => !view.placeholder)) return ["Drop a tab here", "Esc when done"];
  if (panes > 1) return ["Drag a tab to any pane", "Drag here to move this pane. Esc when done"];
  return pane.views.length > 1
    ? ["Drag a tab to any side", "Esc when done"]
    : ["Split this page", "Use the split buttons above. Esc when done"];
}

/**
 * Lies over a page while it is locked. Dragging it moves the pane, or splits off the open tab when
 * the page has only one pane.
 */
export function LockedPageCover({ pane, className }: { pane: WorkspacePane; className?: string }) {
  const root = useWorkspaceStore((state) => state.layout.root);
  const panes = dockLeaves(root).length;
  const active = pane.views.find((view) => view.id === pane.activeViewId) ?? pane.views[0];
  const movable = panes > 1 || pane.views.length > 1;
  const drag = usePointerDrag(
    {
      id: pane.id,
      paneId: pane.id,
      label: paneViewLabel(active),
      scope: "workspace-panes",
      carries: panes === 1 && active ? { "workspace-tabs": active.id } : undefined,
    },
    panes > 1 ? () => liftPanePresentation(root, pane.id) : undefined,
  );
  const [title, hint] = coverWords(pane, panes);
  return (
    <div
      data-reorder-handle={movable ? "" : undefined}
      data-locked-page=""
      onPointerDown={movable ? drag : undefined}
      className={cn(
        "relative grid min-h-0 flex-1 touch-none select-none place-items-center overflow-hidden",
        movable && "cursor-grab active:cursor-grabbing",
        className,
      )}
    >
      <Surface tone="page" aria-hidden="true" className="absolute inset-0 opacity-70" />
      <Surface
        tone="card"
        edge="hairline"
        radius="lg"
        className={cn(
          "relative flex max-w-full flex-col items-center gap-1 px-4 py-2.5",
          "text-center transition-opacity [[data-pointer-dragging]_&]:opacity-0",
        )}
      >
        <Text weight="medium" className="pointer-events-none">
          {title}
        </Text>
        <Text tone="muted" className="pointer-events-none">
          {hint}
        </Text>
        {panes > 1 ? (
          <Button
            size="sm"
            variant="quiet"
            icon={X}
            className="mt-1"
            onPointerDown={(event) => event.stopPropagation()}
            onClick={() => useWorkspaceStore.getState().closePane(pane.id)}
          >
            Close pane
          </Button>
        ) : null}
      </Surface>
    </div>
  );
}
