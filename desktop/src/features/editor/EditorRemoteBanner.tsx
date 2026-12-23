import { Button, Surface, Text } from "@misty/ui";
import type { ProjectTarget } from "./project_access";
import type { RemoteTargetHealth } from "./remote_project_transport";
import { needsSshSetup, SshSetup } from "./SshSetup";

/** Says why a project's computer can't be used now, and what the person can do about it. */
export function EditorRemoteBanner({
  target,
  health,
  waitingDraftCount,
  onRetrySaves,
}: {
  target?: ProjectTarget;
  health: RemoteTargetHealth;
  waitingDraftCount: number;
  onRetrySaves(): void;
}) {
  if (!target || !health.isRemote || (health.online && !health.problem)) return null;
  const waiting = waitingDraftCount
    ? ` ${waitingDraftCount} unsaved ${waitingDraftCount === 1 ? "file is" : "files are"} waiting.`
    : "";
  return (
    <Surface
      tone="card"
      edge="hairline"
      data-slot="editor-remote-banner"
      className="flex shrink-0 items-center justify-between gap-2 border-x-0 border-t-0 px-3 py-1.5"
    >
      {needsSshSetup(health) ? (
        <SshSetup health={health} />
      ) : (
        <>
          <Text size="meta" tone="muted" wrap>
            {(health.problem?.message ??
              `${health.label} is offline. Your edits stay here until it’s back.`) + waiting}
          </Text>
          <div className="flex shrink-0 items-center gap-1.5">
            {waitingDraftCount > 0 && (
              <Button size="sm" variant="secondary" onClick={onRetrySaves}>
                Save again
              </Button>
            )}
            <Button size="sm" variant="primary" onClick={() => void health.recheck()}>
              Check again
            </Button>
          </div>
        </>
      )}
    </Surface>
  );
}
