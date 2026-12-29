import { useCallback, useEffect, useRef, useState } from "react";
import { useCurrentDeviceId } from "@/features/account/remote_devices";
import { memberOf, type SharedWorkspace } from "@misty/work/spaces/shared_workspaces";
import { sharedWorkspacesAPI } from "./shared_api";
import {
  nativeProblem,
  onSetupProgress,
  sharedHere,
  type SetupProgress,
  type SharedAgentHere,
  type SharedWorkspaceHere,
} from "./shared_native";
import { keepSharedWorkspace } from "./use_shared_workspaces";

export type JoiningStep = "computer" | "project" | "setup" | "agent";

/** The end of a step's output is what says why it failed. */
const keptLines = 400;

export interface StepOutput {
  state: SetupProgress["state"];
  lines: string[];
  exitCode: number | null;
}

/** What the server is told about this computer. */
const progressOf = (
  deviceId: string,
  here: SharedWorkspaceHere | undefined,
  agent: SharedAgentHere | undefined,
) => ({
  device_id: deviceId,
  project_ready: Boolean(here?.project.ready),
  setup_version: here?.setup.ready ? here.setup.version : 0,
  agent_ready: Boolean(agent?.ready),
});

export function withProgress(
  output: ReadonlyMap<number, StepOutput>,
  { step, line, state, exitCode }: SetupProgress,
): ReadonlyMap<number, StepOutput> {
  const known = output.get(step);
  const starts = line === null && state === "running";
  return new Map(output).set(step, {
    state,
    exitCode,
    lines: starts
      ? []
      : line === null
        ? (known?.lines ?? [])
        : [...(known?.lines ?? []), line].slice(-keptLines),
  });
}

/**
 * Joining a shared workspace on this computer: the project, its setup steps and the agent. Everyone's row on the
 * server says how far they are, and it is written again whenever this computer finds something else.
 */
export function useJoining(account: string, userId: string, workspace: SharedWorkspace) {
  const currentDeviceId = useCurrentDeviceId();
  const me = memberOf(workspace, userId);
  const active = !workspace.archived_at && sharedHere.available();
  const onThisComputer = Boolean(me?.device_id) && me?.device_id === currentDeviceId;
  const [here, setHere] = useState<SharedWorkspaceHere>();
  const [agent, setAgent] = useState<SharedAgentHere>();
  const [busy, setBusy] = useState<JoiningStep>();
  const [problems, setProblems] = useState<Partial<Record<JoiningStep, string>>>({});
  const [output, setOutput] = useState<ReadonlyMap<number, StepOutput>>(new Map());
  const latest = useRef(workspace);
  useEffect(() => {
    latest.current = workspace;
  });

  const run = useCallback(async (step: JoiningStep, work: () => Promise<void>) => {
    setBusy(step);
    setProblems((known) => ({ ...known, [step]: undefined }));
    try {
      await work();
    } catch (error) {
      setProblems((known) => ({ ...known, [step]: nativeProblem(error).line }));
    } finally {
      setBusy(undefined);
    }
  }, []);

  const check = useCallback(
    async (refresh = false) => {
      const [project, engine] = await Promise.allSettled([
        sharedHere.check(account, latest.current),
        sharedHere.agent(latest.current.engine_id, refresh),
      ]);
      if (project.status === "fulfilled") setHere(project.value);
      if (engine.status === "fulfilled") setAgent(engine.value);
      setProblems((known) => ({
        ...known,
        project: project.status === "rejected" ? nativeProblem(project.reason).line : undefined,
        agent: engine.status === "rejected" ? nativeProblem(engine.reason).line : undefined,
      }));
    },
    [account],
  );

  // Looks again when the steps or the agent change, and when the background program took back what was ready.
  const { id, setup_version: setupVersion, engine_id: engineId } = workspace;
  const ready = Boolean(me?.ready);
  const row = me ? [me.project_ready, me.setup_version, me.agent_ready].join() : "";
  useEffect(() => {
    if (active && onThisComputer) void check();
  }, [active, check, engineId, id, onThisComputer, row, setupVersion]);

  useEffect(() => {
    if (!active || !onThisComputer || ready) return;
    // Signing in to an agent happens in another window.
    const back = () => void check(true);
    window.addEventListener("focus", back);
    return () => window.removeEventListener("focus", back);
  }, [active, check, onThisComputer, ready]);

  useEffect(
    () =>
      active
        ? onSetupProgress(id, (progress) => setOutput((known) => withProgress(known, progress)))
        : undefined,
    [active, id],
  );

  // Tells the server only what it doesn't know yet, and only once both were looked at. It follows what this computer
  // found and not the row itself, so a row the server keeps as it is isn't sent again and again.
  useEffect(() => {
    if (!active || !onThisComputer || !currentDeviceId || !here || !agent) return;
    if (here.setup.running || here.workspaceId !== id) return;
    const known = memberOf(latest.current, userId);
    const now = progressOf(currentDeviceId, here, agent);
    if (
      known?.project_ready === now.project_ready &&
      known.setup_version === now.setup_version &&
      known.agent_ready === now.agent_ready
    )
      return;
    void sharedWorkspacesAPI
      .join(latest.current.space_id, id, now)
      .then(keepSharedWorkspace, (error: unknown) =>
        setProblems((before) => ({ ...before, computer: nativeProblem(error).line })),
      );
  }, [active, agent, currentDeviceId, here, id, onThisComputer, userId]);

  return {
    currentDeviceId,
    onThisComputer,
    here: here?.workspaceId === id ? here : undefined,
    agent,
    busy,
    problems,
    output,
    checkAgain: () => check(true),
    /** Joins with a computer. What that computer still needs is found out there. */
    pick: (deviceId: string) =>
      run("computer", async () => {
        keepSharedWorkspace(
          await sharedWorkspacesAPI.join(
            workspace.space_id,
            id,
            progressOf(deviceId, undefined, undefined),
          ),
        );
      }),
    getProject: () =>
      run("project", async () => setHere(await sharedHere.getProject(account, latest.current))),
    runSetup: (fingerprint: string) =>
      run("setup", async () => {
        setOutput(new Map());
        try {
          setHere(await sharedHere.runSetup(account, latest.current, fingerprint));
        } catch (error) {
          // The steps that did finish stay done.
          await sharedHere.check(account, latest.current).then(setHere, () => undefined);
          throw error;
        }
      }),
    stopSetup: () =>
      void sharedHere
        .stopSetup(id)
        .catch((error: unknown) =>
          setProblems((known) => ({ ...known, setup: nativeProblem(error).line })),
        ),
  };
}

export type Joining = ReturnType<typeof useJoining>;
