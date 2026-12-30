import { useLayoutEffect } from "react";
import { setBrowserWebviewsSuspended } from "@/features/app-windows";
import { lazyPart } from "@/shared/lib/LazyPart";
import {
  openTrackerThread,
  startTrackerThread,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/task_workspace";

const ExternalTrackerPanel = lazyPart(() =>
  import("@/desktop/shell/DesktopLayout/build-page/workspaces/ExternalTrackerPanel").then(
    (m) => m.ExternalTrackerPanel,
  ),
);

/** Finds a Linear or Jira issue and starts its thread in a folder, or opens the one it has. */
export function StartFromIssue({
  account,
  scope,
  folder,
  onClose,
}: {
  account: string;
  scope: string;
  folder: string;
  onClose(): void;
}) {
  useLayoutEffect(() => {
    setBrowserWebviewsSuspended(true, "external-trackers");
    return () => setBrowserWebviewsSuspended(false, "external-trackers");
  }, []);
  return (
    <ExternalTrackerPanel
      scope={scope}
      personal
      onVisit={(id) => {
        onClose();
        openTrackerThread(scope, id);
      }}
      onCreate={(title, trackerRef) => {
        onClose();
        void startTrackerThread({ account, scope }, title, trackerRef, folder);
      }}
      onClose={onClose}
    />
  );
}
