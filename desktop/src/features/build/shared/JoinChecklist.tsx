import { useEffect, type ReactNode } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  OptionSelect,
  PaneLoading,
  RowGroup,
  RowGroupStack,
  SettingsRow,
  StateMark,
} from "@misty-ui/desktop";
import { EngineNextStep, useEngineReadiness } from "@features/agents";
import { engineDisplayName } from "@features/agents/engineCatalog";
import { computerDevicesOf, useRemoteDevicesStore } from "@features/account";
import type { EngineId } from "@misty/agent-kit/engines/engineNames";
import { joiningSteps, memberOf, type SharedWorkspace } from "@misty/live/spaces/sharedWorkspaces";
import { SetupSteps } from "./SetupSteps";
import type { Joining } from "./useJoining";

function Step({
  label,
  description,
  done,
  problem,
  control,
  children,
}: {
  label: string;
  description: string;
  done: boolean;
  problem?: string | null;
  control?: ReactNode;
  children?: ReactNode;
}) {
  return (
    <RowGroup>
      <SettingsRow
        leading={
          done ? (
            <StateMark kind="done" />
          ) : problem ? (
            <StateMark kind="failed" label="Didn’t work" />
          ) : (
            <StateMark kind="waiting" label="Still to do" />
          )
        }
        label={label}
        description={description}
      >
        {control}
      </SettingsRow>
      {problem && !done ? <FieldError className="px-3 pb-2" message={problem} /> : null}
      {children}
    </RowGroup>
  );
}

/** Where this person's messages run. The other steps are done on that computer. */
function ComputerStep({
  joining,
  picked,
  pickedName,
}: {
  joining: Joining;
  picked: string;
  pickedName: string;
}) {
  const devices = useRemoteDevicesStore((state) => state.devices);
  const load = useRemoteDevicesStore((state) => state.load);
  useEffect(() => void load(), [load]);
  const { currentDeviceId, busy, problems } = joining;
  const computers = computerDevicesOf(devices).filter((device) => !device.revoked_at);
  const working = busy !== undefined;
  const elsewhere = Boolean(picked) && picked !== currentDeviceId;
  return (
    <Step
      label="Pick your computer"
      description={
        elsewhere
          ? `Open Misty on ${pickedName || "that computer"} to finish the other steps there.`
          : "Your messages run on it, with your own agent. Nobody else can run anything there."
      }
      done={Boolean(picked)}
      problem={problems.computer}
      control={
        <>
          {!picked && currentDeviceId ? (
            <Button disabled={working} onClick={() => void joining.pick(currentDeviceId)}>
              Use this one
            </Button>
          ) : null}
          {computers.length > 1 || (picked && !computers.some((item) => item.id === picked)) ? (
            <OptionSelect
              aria-label="Your computer"
              placeholder="Choose another"
              value={picked}
              disabled={working}
              options={computers.map((device) => ({
                value: device.id,
                label:
                  device.id === currentDeviceId ? `${device.name} (this computer)` : device.name,
                disabled: !device.confirmed_at,
              }))}
              onValueChange={(id) => id !== picked && void joining.pick(id)}
            />
          ) : null}
        </>
      }
    />
  );
}

function AgentStep({ joining, engine, done }: { joining: Joining; engine: string; done: boolean }) {
  const { view, state } = useEngineReadiness(engine);
  const { agent, checkAgain, problems } = joining;
  const name = agent?.name || engineDisplayName(engine);
  useEffect(() => {
    if (state === "ready") void checkAgain();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- only when the agent gets ready
  }, [state]);
  return (
    <Step
      label={`Set up ${name}`}
      description={done ? "Installed and signed in." : "Install it and sign in as yourself."}
      done={done}
      problem={problems.agent || [agent?.problem, agent?.setupHint].filter(Boolean).join(" ")}
      control={
        done ? undefined : state === "ready" ? (
          <Button onClick={() => void checkAgain()}>Check again</Button>
        ) : (
          <EngineNextStep engine={engine as EngineId} view={view} state={state} />
        )
      }
    />
  );
}

/** What is left before this person can send a message, one step under another. */
export function JoinChecklist({
  account,
  userId,
  workspace,
  joining,
}: {
  account: string;
  userId: string;
  workspace: SharedWorkspace;
  joining: Joining;
}) {
  const steps = joiningSteps(workspace, userId);
  const me = memberOf(workspace, userId);
  const { here, busy, problems, onThisComputer } = joining;
  const project = steps.project || Boolean(here?.project.ready);
  const setup = here?.setup;
  // The files the steps read are only known once the project is here.
  const nothingToRun =
    here?.project.ready && !here.setup.steps.length && !here.setup.reviewFiles.length;
  // Steps end without an error of their own, so what went wrong is in their output.
  const failed =
    busy !== "setup" && [...joining.output.values()].some((step) => step.state === "failed");
  return (
    <RowGroupStack>
      <ComputerStep
        joining={joining}
        picked={me?.device_id ?? ""}
        pickedName={me?.device_name ?? ""}
      />
      <Step
        label="Get the project"
        description={
          project
            ? `On the shared branch ${workspace.branch}.`
            : "Misty clones it with your own access to the repository, into a folder of its own."
        }
        done={project}
        problem={problems.project || here?.project.problem}
        control={
          !onThisComputer || project ? undefined : busy === "project" ? (
            <PaneLoading row label="Getting the project" />
          ) : (
            <Button disabled={busy !== undefined} onClick={() => void joining.getProject()}>
              {problems.project || here?.project.problem ? "Try again" : "Get"}
            </Button>
          )
        }
      />
      <Step
        label="Run the setup steps"
        description={
          nothingToRun
            ? "This project has none."
            : setup?.changed && !setup.ready
              ? "They changed since you approved them, so look at them again."
              : "You see them first. Running them approves exactly what is shown."
        }
        done={steps.setup}
        problem={
          problems.setup ||
          (failed ? "A step failed. Look at what it says, fix that, then run them again." : "")
        }
      >
        {here && onThisComputer && here.project.ready && !steps.setup ? (
          <SetupSteps
            account={account}
            here={here}
            output={joining.output}
            busy={busy === "setup"}
            onRun={(fingerprint) => void joining.runSetup(fingerprint)}
            onStop={joining.stopSetup}
          />
        ) : null}
      </Step>
      {onThisComputer ? (
        <AgentStep joining={joining} engine={workspace.engine_id} done={steps.agent} />
      ) : (
        <Step
          label={`Set up ${engineDisplayName(workspace.engine_id)}`}
          description="Install it and sign in as yourself."
          done={steps.agent}
        />
      )}
    </RowGroupStack>
  );
}

export function JoinDialog({
  account,
  userId,
  workspace,
  joining,
  onClose,
}: {
  account: string;
  userId: string;
  workspace: SharedWorkspace;
  joining: Joining;
  onClose(): void;
}) {
  const { ready } = joiningSteps(workspace, userId);
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="md" layout="scroll">
        <DialogHeader>
          <DialogTitle>{`Join “${workspace.name}”`}</DialogTitle>
          <DialogDescription>
            {ready
              ? "You can send messages here now."
              : "You can send messages once these are done. Until then you can read along."}
          </DialogDescription>
        </DialogHeader>
        <DialogBody>
          <JoinChecklist
            account={account}
            userId={userId}
            workspace={workspace}
            joining={joining}
          />
        </DialogBody>
        <DialogFooter>
          <Button variant={ready ? "primary" : "secondary"} onClick={onClose}>
            {ready ? "Done" : "Close"}
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
