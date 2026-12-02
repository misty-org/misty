import { useEffect, useState } from "react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  Input,
  Text,
} from "@misty/ui";
import { toolsAPI, type GitStatus } from "@/features/tools";
import { tasksAPI } from "./tasks_api";
import type { SpaceProject } from "./task_types";

const repoPattern = /^(?:https:\/\/github\.com\/)?([\w.-]+\/[\w.-]+?)(?:\.git)?\/?$/;

type Unreached = "tools" | "sign-in" | "access";

function unreached(reach: GitStatus): Unreached | null {
  if (reach.git && reach.reachesRepo) return null;
  if (!reach.git || !reach.gh) return "tools";
  if (!reach.ghSignedIn) return "sign-in";
  return "access";
}

function unreachedLine(why: Unreached, repo: string) {
  switch (why) {
    case "tools":
      return `Misty checks ${repo} with Git and GitHub CLI. Get them from Tools in Explore, then try again.`;
    case "sign-in":
      return `${repo} isn't public. Sign in to GitHub so Misty can check it.`;
    case "access":
      return `Your GitHub account can't reach ${repo}. Check its name, or ask its owner for access.`;
  }
}

const errorOf = (cause: unknown, fallback: string) =>
  cause instanceof Error ? cause.message : typeof cause === "string" ? cause : fallback;

export function NewProjectDialog({
  spaceId,
  onClose,
  onCreated,
}: {
  spaceId: string;
  onClose(): void;
  onCreated(project: SpaceProject): void;
}) {
  const [repo, setRepo] = useState("");
  const [name, setName] = useState("");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [why, setWhy] = useState<Unreached | null>(null);
  const [signIn, setSignIn] = useState<{ code: string | null } | null>(null);
  const match = repoPattern.exec(repo.trim());
  const noRepo = !repo.trim();
  const ready = noRepo ? Boolean(name.trim()) : Boolean(match);

  useEffect(() => {
    const stop = toolsAPI.onGhSignIn((event) => {
      if (event.phase === "code" || event.phase === "browser")
        setSignIn({ code: event.code ?? null });
    });
    return () => void stop.then((unlisten) => unlisten());
  }, []);

  const create = async () => {
    if (!ready || busy) return;
    const githubRepo = match?.[1] ?? "";
    setBusy(true);
    setError("");
    setWhy(null);
    try {
      if (githubRepo) {
        const problem = unreached(await toolsAPI.gitStatus(githubRepo));
        if (problem) {
          setWhy(problem);
          return;
        }
      }
      const made = await tasksAPI.createProject(spaceId, {
        ...(githubRepo ? { github_repo: githubRepo } : {}),
        ...(name.trim() ? { name: name.trim() } : {}),
      });
      onCreated(made);
      onClose();
    } catch (cause) {
      setError(errorOf(cause, "The project couldn't be made. Try again."));
    } finally {
      setBusy(false);
    }
  };

  const startSignIn = () => {
    setError("");
    setSignIn({ code: null });
    void toolsAPI
      .ghSignIn()
      .then(
        () => create(),
        (cause: unknown) => setError(errorOf(cause, "GitHub sign-in didn't finish. Try again.")),
      )
      .finally(() => setSignIn(null));
  };

  const fieldError =
    repo.trim() && !match
      ? "Use owner/repository, or paste its GitHub address."
      : match && why
        ? unreachedLine(why, match[1])
        : error || undefined;

  return (
    <Dialog open onOpenChange={(open) => (open || signIn ? undefined : onClose())}>
      <DialogContent size="sm">
        <DialogHeader>
          <DialogTitle>New project</DialogTitle>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-4">
          <Field label="Name">
            <Input
              autoFocus
              value={name}
              maxLength={80}
              placeholder={match ? match[1].split("/")[1] : ""}
              onChange={(event) => setName(event.target.value)}
              onKeyDown={(event) => {
                if (event.key === "Enter") void create();
              }}
            />
          </Field>
          <Field label="GitHub repository (optional)" error={fieldError}>
            <Input
              value={repo}
              placeholder="owner/repository"
              onChange={(event) => {
                setRepo(event.target.value);
                setWhy(null);
                setError("");
              }}
              onKeyDown={(event) => {
                if (event.key === "Enter") void create();
              }}
            />
          </Field>
          {signIn?.code ? (
            <Text size="body" wrap>
              Enter {signIn.code} on GitHub's page to finish signing in.
            </Text>
          ) : null}
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" disabled={Boolean(signIn)} onClick={onClose}>
            Cancel
          </Button>
          {why === "sign-in" ? (
            <Button variant="primary" disabled={busy || Boolean(signIn)} onClick={startSignIn}>
              Sign in to GitHub
            </Button>
          ) : (
            <Button variant="primary" disabled={!ready || busy} onClick={() => void create()}>
              Create project
            </Button>
          )}
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
