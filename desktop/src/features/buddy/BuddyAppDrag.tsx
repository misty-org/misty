import { AlertTriangle, ExternalLink, FolderOpen, RotateCcw } from "lucide-react";
import { Button, DraggableAppTile, Surface, Text } from "@misty-ui/desktop";

/** The running app as macOS knows it, which is what a person drags into System Settings. */
export interface BuddyAppIdentity {
  appName: string;
  appPath: string;
  isAppBundle: boolean;
}

export interface BuddyAppDragActions {
  onOpenSettings: () => void;
  onRevealApp: () => void;
  onStartDrag: () => void;
  onReset: () => void;
}

/** Opens one System Settings list and hands the person the app to drag into it. */
export function BuddyAppDrag({
  app,
  paneLabel,
  busy,
  onOpenSettings,
  onRevealApp,
  onStartDrag,
  onReset,
}: BuddyAppDragActions & {
  app: BuddyAppIdentity;
  paneLabel: string;
  busy: boolean;
}) {
  const { appName, appPath, isAppBundle } = app;
  return (
    <div className="flex flex-col gap-2.5">
      {!isAppBundle ? (
        <div className="flex items-start gap-2 rounded-lg border border-tone-amber/30 bg-tone-amber/10 px-3 py-2">
          <AlertTriangle aria-hidden className="mt-0.5 text-tone-amber" />
          <Text bare size="caption" tone="default" wrap>
            Running as an unbundled dev binary (<code>{appName}</code>). macOS tracks permissions
            per exact binary — dragging this binary in works for this session, or run a packaged{" "}
            <code>.app</code> bundle for stable grants across rebuilds.
          </Text>
        </div>
      ) : null}

      <Surface tone="page" edge="hairline" radius="xl" className="flex flex-col gap-2 p-3">
        <div className="flex items-center justify-between gap-2">
          <Text bare size="caption" weight="semibold" tone="bright">
            1. Open {paneLabel}
          </Text>
          <Button
            size="sm"
            variant="secondary"
            icon={ExternalLink}
            disabled={busy}
            onClick={onOpenSettings}
          >
            Open Settings
          </Button>
        </div>

        <Text bare size="caption" weight="semibold" tone="bright" className="mt-1">
          2. Drag {appName} directly into the System Settings list
        </Text>
        <DraggableAppTile
          appName={appName}
          appPath={appPath}
          isAppBundle={isAppBundle}
          hint={`Press and drag into ${paneLabel}`}
          onDragStartNative={onStartDrag}
        />
        <div className="flex items-center justify-between gap-2 pt-0.5">
          <Button size="sm" variant="quiet" icon={FolderOpen} disabled={busy} onClick={onRevealApp}>
            Reveal in Finder
          </Button>
          <Button
            size="sm"
            variant="quiet"
            icon={RotateCcw}
            disabled={busy || !isAppBundle}
            onClick={onReset}
          >
            Reset stale entry
          </Button>
        </div>
      </Surface>
    </div>
  );
}
