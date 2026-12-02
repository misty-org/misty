import { useCallback, useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  FieldError,
  PaneLoading,
  ProgressPill,
  Text,
} from "@misty/ui";
import { errorText } from "@/features/agents/context-panel/project_api";
import { useChatFolders } from "@/features/agents/shared-folders/chat_folder";
import { useChatProjects, type ChatProject } from "./chat_projects";
import { toolsAPI, type GitStatus } from "@/features/tools";
import { platform } from "@/shared/platform/os";
import { projectNative } from "./project_native";

type Need = "git" | "gh" | "sign-in" | "access" | "place" | "folder";

type Step =
  | { kind: "checking" }
  | { kind: "check-failed"; error: string }
  | { kind: "ready"; need: Need; gitTool: boolean; systemGit: boolean }
  | { kind: "cloning" };

const GH = "gh";
const GIT = "git";

function needOf(reach: GitStatus): Need {
  if (reach.git && reach.reachesRepo) return "place";
  if (!reach.git) return "git";
  if (!reach.gh) return "gh";
  if (!reach.ghSignedIn) return "sign-in";
  return "access";
}

const getLabels = {
  gh: ["Get GitHub CLI"],
  git: ["Get Git"],
} as const;

function lineOf(need: Need, repo: string, canGetGit: boolean, name: string): string {
  switch (need) {
    case "folder":
      return `${name} has no GitHub repository. Choose the folder on this computer its chats work in.`;
    case "git":
      return canGetGit
        ? `Git isn't on this computer yet. Get it to clone ${repo}.`
        : "Git isn't on this computer yet. Install it, then try again.";
    case "gh":
      return `Git can't reach ${repo} yet. Get GitHub CLI to sign in to GitHub.`;
    case "sign-in":
      return `Sign in to GitHub so git can reach ${repo}.`;
    case "access":
      return `Your GitHub account can't reach ${repo}. Ask its owner for access, then try again.`;
    case "place":
      return `Choose where to keep your copy of ${repo} on this computer.`;
  }
}

export function ProjectCloneDialog({
  project,
  onClose,
  onCloned,
}: {
  project: ChatProject;
  onClose(): void;
  onCloned(project: ChatProject): void;
}) {
  const [step, setStep] = useState<Step>({ kind: "checking" });
  const [error, setError] = useState("");
  const [installing, setInstalling] = useState<{ id: string; value?: number } | null>(null);
  const [signIn, setSignIn] = useState<{ code: string | null } | null>(null);
  const [gettingGit, setGettingGit] = useState(false);
  const [settingClone, setSettingClone] = useState(false);

  const check = useCallback(() => {
    setError("");
    if (!project.repo) {
      setStep({ kind: "ready", need: "folder", gitTool: false, systemGit: false });
      return;
    }
    setStep({ kind: "checking" });
    void Promise.all([toolsAPI.gitStatus(project.repo), toolsAPI.list().catch(() => [])]).then(
      ([reach, tools]) =>
        setStep({
          kind: "ready",
          need: needOf(reach),
          gitTool: tools.some((tool) => tool.id === GIT),
          systemGit: platform() === "macos",
        }),
      (reason: unknown) => setStep({ kind: "check-failed", error: errorText(reason) }),
    );
  }, [project.repo]);

  useEffect(check, [check]);

  useEffect(() => {
    const stop = toolsAPI.onInstall((event) => {
      if (event.phase === undefined && event.total > 0)
        setInstalling((current) =>
          current?.id === event.id
            ? { id: event.id, value: event.received / event.total }
            : current,
        );
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  useEffect(() => {
    const stop = toolsAPI.onGhSignIn((event) => {
      if (event.phase === "code" || event.phase === "browser")
        setSignIn({ code: event.code ?? null });
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  const install = (id: string) => {
    setError("");
    setInstalling({ id, value: 0 });
    void toolsAPI
      .install(id)
      .then(check, (reason: unknown) => setError(errorText(reason)))
      .finally(() => setInstalling(null));
  };

  const installSystemGit = () => {
    setError("");
    setGettingGit(true);
    void projectNative
      .installSystemGit()
      .then(check, (reason: unknown) => setError(errorText(reason)))
      .finally(() => setGettingGit(false));
  };

  const startSignIn = () => {
    setError("");
    setSignIn({ code: null });
    void toolsAPI
      .ghSignIn()
      .then(check, (reason: unknown) => setError(errorText(reason)))
      .finally(() => setSignIn(null));
  };

  const choosePlace = async () => {
    setError("");
    const parent = await useChatFolders
      .getState()
      .pickProjectParent()
      .catch((reason: unknown) => {
        setError(errorText(reason));
        return null;
      });
    if (!parent) return;
    setStep({ kind: "cloning" });
    try {
      const path = await projectNative.clone(project.spaceId, project.id, project.repo, parent);
      useChatProjects.getState().cloned(project.spaceId, project.id, path);
      onCloned({ ...project, clone: path });
    } catch (reason) {
      setError(errorText(reason));
      setStep({ kind: "ready", need: "place", gitTool: false, systemGit: false });
    }
  };

  const pickOwnClone = async () => {
    setError("");
    const folder = await useChatFolders
      .getState()
      .pickProjectParent()
      .catch((reason: unknown) => {
        setError(errorText(reason));
        return null;
      });
    if (!folder) return;
    setSettingClone(true);
    try {
      const path = await projectNative.useClone(project.spaceId, project.id, folder);
      useChatProjects.getState().cloned(project.spaceId, project.id, path);
      onCloned({ ...project, clone: path });
    } catch (reason) {
      setError(errorText(reason));
    } finally {
      setSettingClone(false);
    }
  };

  const busy =
    Boolean(installing || signIn) || gettingGit || settingClone || step.kind === "cloning";

  return (
    <Dialog
      open
      onOpenChange={(open) => {
        if (!open && step.kind !== "cloning") onClose();
      }}
    >
      <DialogContent size="sm" hideClose={step.kind === "cloning"}>
        <DialogHeader>
          <DialogTitle>
            {project.repo ? `Clone ${project.name}` : `Choose ${project.name}'s folder`}
          </DialogTitle>
        </DialogHeader>
        <DialogBody className="grid gap-3">
          {step.kind === "checking" ? (
            <PaneLoading inline label="Checking git" />
          ) : step.kind === "check-failed" ? (
            <PaneLoading
              inline
              label="Checking git"
              what="the check"
              error={step.error}
              onRetry={check}
            />
          ) : step.kind === "cloning" ? (
            <PaneLoading inline label={`Cloning ${project.repo}`} stallAfterMs={false} />
          ) : (
            <>
              <Text size="body" tone="muted" wrap>
                {lineOf(step.need, project.repo, step.systemGit || step.gitTool, project.name)}
              </Text>
              {signIn?.code ? (
                <Text size="body" wrap>
                  Enter {signIn.code} on GitHub's page to finish signing in.
                </Text>
              ) : null}
            </>
          )}
          <FieldError message={error} />
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={busy} onClick={onClose}>
            Cancel
          </Button>
          {step.kind === "ready" && step.need !== "folder" ? (
            <Button variant="secondary" disabled={busy} onClick={() => void pickOwnClone()}>
              Use a clone I have
            </Button>
          ) : null}
          {step.kind !== "ready" ? null : installing ? (
            <ProgressPill
              size="lg"
              value={installing.value}
              label={installing.id === GH ? "Getting GitHub CLI" : "Getting Git"}
              widthOf={installing.id === GH ? getLabels.gh : getLabels.git}
            />
          ) : step.need === "gh" ? (
            <Button variant="get" onClick={() => install(GH)}>
              {getLabels.gh[0]}
            </Button>
          ) : step.need === "git" && step.systemGit ? (
            <Button variant="get" disabled={busy} onClick={installSystemGit}>
              {getLabels.git[0]}
            </Button>
          ) : step.need === "git" && step.gitTool ? (
            <Button variant="get" onClick={() => install(GIT)}>
              {getLabels.git[0]}
            </Button>
          ) : step.need === "sign-in" ? (
            <Button variant="primary" disabled={busy} onClick={startSignIn}>
              Sign in to GitHub
            </Button>
          ) : step.need === "folder" ? (
            <Button variant="primary" disabled={busy} onClick={() => void pickOwnClone()}>
              Choose folder
            </Button>
          ) : step.need === "place" ? (
            <Button variant="primary" disabled={busy} onClick={() => void choosePlace()}>
              Choose folder
            </Button>
          ) : (
            <Button variant="primary" onClick={check}>
              Try again
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
