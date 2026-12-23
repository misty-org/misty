import { WorkspaceSessionList, type ResourceSession } from "@misty/ui";
import { copySessionId } from "./use_workspace_sessions";

/** What is running in the workspace, in its Activity. */
export function RunningSessions({
  sessions,
  busy,
  onRefresh,
  onResume,
  onStop,
}: {
  sessions: readonly ResourceSession[];
  busy: boolean;
  onRefresh(): void;
  onResume(session: ResourceSession): void;
  onStop(session: ResourceSession): Promise<void>;
}) {
  return (
    <section aria-label="Running sessions" className="mx-2 flex flex-col py-3">
      <WorkspaceSessionList
        sessions={sessions}
        busy={busy}
        onRefresh={onRefresh}
        onResume={onResume}
        onStop={onStop}
        onCopyId={(session) => void copySessionId(session)}
      />
    </section>
  );
}
