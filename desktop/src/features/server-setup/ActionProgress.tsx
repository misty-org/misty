import {
  CodeBlock,
  Disclosure,
  PaneLoading,
  SettingsRow,
  SettingsSection,
  StateMark,
} from "@misty-ui/desktop";
import { Problems } from "./Problems";
import type { ServerWizardStage } from "./serverWizard";
import type { ServerActionRun } from "./useServerActionStore";

const stageNames: Record<ServerWizardStage, string> = {
  server: "Reach the server",
  docker: "Install Docker",
  code: "Get Misty’s server",
  settings: "Write the settings",
  backup: "Back up",
  start: "Start everything",
  connect: "Connect to the internet",
};

/** How an install, update or backup is going, part by part, with what the server printed. */
export function ActionProgress({ run }: { run: ServerActionRun }) {
  return (
    <div className="grid gap-3">
      {run.stages.length ? (
        <SettingsSection>
          {run.stages.map((stage) => (
            <SettingsRow key={stage.id} compact label={stageNames[stage.id]}>
              <StateMark kind={stage.state} />
            </SettingsRow>
          ))}
        </SettingsSection>
      ) : run.running ? (
        <PaneLoading row label="Reaching the server" />
      ) : null}
      {run.lines.length ? (
        <Disclosure title="Details">
          <CodeBlock className="max-h-64 overflow-y-auto" code={run.lines.join("\n")} />
        </Disclosure>
      ) : null}
      <Problems problems={run.problems} />
    </div>
  );
}
