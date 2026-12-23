import { ArrowLeft } from "lucide-react";
import { useMemo, useState, useRef, useLayoutEffect } from "react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogTitle,
  DialogHeader,
  DialogBody,
  DialogFooter,
  Field,
  PaneLoading,
  ProjectSourcePicker,
  type ProjectSource,
  FieldError,
  IconButton,
  Input,
  Text,
  notify,
  useTouch,
} from "@misty/ui";
import { pickPaths } from "@/shared/lib/file_pick";
import { projectRepositoryPort } from "./project_ports";
import { addGettingStarted } from "./getting_started";
import { saveProjectRepository } from "./use_tasks";
import { tasksAPI } from "./tasks_api";
import type { SpaceProject } from "./task_types";
import { shortRepoName, useProjectRepositoryStore } from "./project_repository_store";

import { normalizeGithubRepo, shareableRemote } from "./project_source";

import { useRepositoryKey } from "./use_checkout_picker";

type SourceStep = "sources" | ProjectSource;

interface SourceDialogProps {
  spaceId: string;
  onClose(): void;
}

interface CreateProjectProps extends SourceDialogProps {
  guided: boolean;
  me?: string;
  onCreated(project: SpaceProject): void;
}

interface LinkRepositoryProps extends SourceDialogProps {
  project: SpaceProject;
  onLinked(): void;
}

export function NewProjectDialog(props: CreateProjectProps) {
  const key = useRepositoryKey(props.spaceId);
  return <ProjectSourceDialog key={key} {...props} />;
}

export function LinkRepositoryDialog(props: LinkRepositoryProps) {
  const key = useRepositoryKey(props.spaceId, props.project);
  if (!props.project.can_manage) return null;
  return <ProjectSourceDialog key={key} {...props} />;
}

function ProjectSourceDialog(props: CreateProjectProps | LinkRepositoryProps) {
  const { spaceId, onClose } = props;
  const linking = "project" in props;
  const touch = useTouch();
  const live = useRef(false);
  useLayoutEffect(() => {
    live.current = true;
    return () => {
      live.current = false;
    };
  }, []);
  const [step, setStep] = useState<SourceStep>("sources");
  const [query, setQuery] = useState("");

  const [name, setName] = useState("");
  const [description, setDescription] = useState("");
  const [repoUrl, setRepoUrl] = useState("");
  const [githubSlug, setGithubSlug] = useState("");
  const [localUrl, setLocalUrl] = useState("");
  const [repoBranch, setRepoBranch] = useState("");
  const [localFolder, setLocalFolder] = useState("");
  const [picking, setPicking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const setCheckout = useProjectRepositoryStore((state) => state.setCheckout);
  const clearCheckout = useProjectRepositoryStore((state) => state.clearCheckout);

  const pickLocalFolder = async () => {
    setPicking(true);
    setError("");
    try {
      const [picked] = await pickPaths({ folders: true, title: "Choose a Git repository folder" });
      if (!picked || !live.current) return;
      setLocalFolder("");
      setLocalUrl("");
      setRepoBranch("");
      const info = await projectRepositoryPort.get().remoteInfo(picked);
      if (!live.current) return;
      if (!shareableRemote(info.url)) {
        setError("Choose a Git folder with an HTTPS or SSH remote without embedded credentials.");
        return;
      }
      setLocalFolder(info.root || picked);
      setLocalUrl(info.url);
      setRepoBranch(info.defaultBranch);
      if (!linking && (!name.trim() || name === shortRepoName(localUrl).split("/").pop())) {
        const repoName = shortRepoName(info.url).split("/").pop() ?? "";
        if (repoName) setName(repoName);
      }
    } catch (cause) {
      setError(
        cause instanceof Error && cause.message
          ? cause.message
          : "Couldn't read Git remote from that folder.",
      );
    } finally {
      setPicking(false);
    }
  };

  const openSource = (id: ProjectSource, filter: string) => {
    setQuery(filter);
    setError("");
    setStep(id);
    if (id === "local" && !localFolder) {
      void pickLocalFolder();
    }
  };

  const goBack = () => {
    if (busy || picking) return;
    setError("");
    setStep("sources");
  };

  const effectiveRepoUrl = useMemo(() => {
    if (step === "github") return normalizeGithubRepo(githubSlug)?.url ?? "";
    if (step === "local") return localUrl.trim();
    if (step === "url") return repoUrl.trim();
    return "";
  }, [githubSlug, localUrl, repoUrl, step]);

  const effectiveName = useMemo(() => {
    if (name.trim()) return name.trim();
    if (step === "github") return normalizeGithubRepo(githubSlug)?.suggestedName ?? "";
    if (step === "url" && repoUrl.trim()) {
      return shortRepoName(repoUrl).split("/").pop() ?? "";
    }
    return "";
  }, [githubSlug, name, repoUrl, step]);

  const ready =
    step !== "sources" &&
    !picking &&
    (linking || Boolean(effectiveName)) &&
    (step === "blank" || Boolean(effectiveRepoUrl));

  const submit = async () => {
    if (busy || picking) return;
    if (step === "github" && !normalizeGithubRepo(githubSlug)) {
      setError("Enter a GitHub repository as owner/repo.");
      return;
    }
    if (effectiveRepoUrl && !shareableRemote(effectiveRepoUrl)) {
      setError("Enter an HTTPS or SSH remote without credentials or query parameters.");
      return;
    }
    if (!ready) return;
    setBusy(true);
    setError("");
    let project: SpaceProject;
    try {
      const trimmedBranch = step === "local" ? repoBranch.trim() : "";
      if (linking) {
        await saveProjectRepository(spaceId, props.project.id, effectiveRepoUrl, trimmedBranch);
        if (!live.current) return;
        if (step === "local") setCheckout(props.project.id, localFolder);
        else if (props.project.repository_url !== effectiveRepoUrl) clearCheckout(props.project.id);
        props.onLinked();
        return;
      }
      project = await tasksAPI.createProject(spaceId, {
        name: effectiveName,
        description: description.trim() || undefined,
        repository_url: effectiveRepoUrl || undefined,
        repository_default_branch: effectiveRepoUrl && trimmedBranch ? trimmedBranch : undefined,
      });
    } catch (cause) {
      setError(
        cause instanceof Error && cause.message
          ? cause.message
          : linking
            ? "Couldn't link that repository. Try again."
            : "The project couldn't be made. Try again.",
      );
      setBusy(false);
      return;
    }
    if (!live.current) return;
    if (step === "local" && localFolder) setCheckout(project.id, localFolder);
    setBusy(false);
    onClose();
    props.onCreated(project);
    if (props.guided)
      void addGettingStarted(spaceId, project.id, { assignee: props.me }).catch(() =>
        notify({ message: "The getting-started tasks couldn't be added.", tone: "error" }),
      );
  };

  const leave = () => {
    if (!busy && !picking) onClose();
  };

  const handleKeyDown = (event: React.KeyboardEvent) => {
    if (step === "sources" || event.nativeEvent.isComposing) return;
    if (
      event.key === "Backspace" &&
      document.activeElement?.tagName !== "INPUT" &&
      document.activeElement?.tagName !== "TEXTAREA"
    ) {
      event.preventDefault();
      goBack();
    }
  };

  const stepTitle =
    step === "blank"
      ? "New project"
      : step === "local"
        ? "Local folder"
        : step === "url"
          ? "Git URL"
          : step === "github"
            ? "GitHub repository"
            : linking
              ? "Link repository"
              : "New project";

  return (
    <Dialog open onOpenChange={(open) => (open ? undefined : leave())}>
      <DialogContent
        layout="scroll"
        placement="top"
        onKeyDown={handleKeyDown}
        onInteractOutside={(event) => {
          if (
            busy ||
            picking ||
            (step !== "sources" && (name || repoUrl || description || githubSlug || localFolder))
          )
            event.preventDefault();
        }}
      >
        <DialogHeader>
          <div className="flex min-w-0 items-center gap-2">
            {step !== "sources" && (
              <IconButton label="Back to sources" disabled={picking || busy} onClick={goBack}>
                <ArrowLeft />
              </IconButton>
            )}
            <DialogTitle>
              {step === "sources" && linking
                ? "Link repository to " + props.project.name
                : stepTitle}
            </DialogTitle>
          </div>
        </DialogHeader>
        <DialogBody>
          {step === "sources" ? (
            <ProjectSourcePicker
              initialQuery={query}
              linking={linking}
              allowLocal={!touch && Boolean(projectRepositoryPort.maybe())}
              onSelect={openSource}
            />
          ) : (
            <div className="flex min-w-0 flex-col gap-4" aria-busy={busy || picking}>
              {step === "local" && (
                <div className="flex items-center justify-between gap-3">
                  <div className="min-w-0">
                    <Text as="div" size="meta" tone="muted">
                      Selected folder
                    </Text>
                    {picking ? (
                      <PaneLoading inline label="Read folder" />
                    ) : (
                      <Text as="div" size="control" title={localFolder}>
                        {localFolder || "No folder chosen yet"}
                      </Text>
                    )}
                    {localUrl && (
                      <Text as="div" size="meta" tone="muted">
                        {shortRepoName(localUrl)}
                        {repoBranch ? " on " + repoBranch : ""}
                      </Text>
                    )}
                  </div>
                  <Button
                    variant="secondary"
                    disabled={picking || busy}
                    onClick={() => void pickLocalFolder()}
                  >
                    {localFolder ? "Change" : "Browse…"}
                  </Button>
                </div>
              )}
              {(step === "url" || step === "github") && (
                <Field label={stepTitle}>
                  <Input
                    aria-label={stepTitle}
                    autoFocus
                    value={step === "url" ? repoUrl : githubSlug}
                    placeholder={
                      step === "url"
                        ? "https://github.com/org/repo.git or git@github.com:org/repo.git"
                        : "owner/repo (e.g. misty-org/misty)"
                    }
                    disabled={busy}
                    onChange={(event) => {
                      if (step === "url") setRepoUrl(event.target.value);
                      else setGithubSlug(event.target.value);
                      setError("");
                    }}
                    onKeyDown={(event) => {
                      if (
                        event.key === "Enter" &&
                        !event.repeat &&
                        !event.nativeEvent.isComposing &&
                        event.nativeEvent.keyCode !== 229
                      )
                        void submit();
                    }}
                  />
                </Field>
              )}
              {!linking && (
                <Field
                  label={
                    step === "url" || step === "github" ? "Project name (optional)" : "Project name"
                  }
                >
                  <Input
                    value={name}
                    maxLength={80}
                    autoFocus={step === "blank" || step === "local"}
                    placeholder={
                      step === "url" || step === "github"
                        ? (shareableRemote(effectiveRepoUrl) && effectiveName) ||
                          "Defaults to repository name"
                        : "e.g. Mobile App"
                    }
                    disabled={busy}
                    onChange={(event) => {
                      setName(event.target.value);
                      setError("");
                    }}
                    onKeyDown={(event) => {
                      if (
                        event.key === "Enter" &&
                        !event.repeat &&
                        !event.nativeEvent.isComposing &&
                        event.nativeEvent.keyCode !== 229
                      )
                        void submit();
                    }}
                  />
                </Field>
              )}
              {step === "blank" && (
                <Field label="Description (optional)">
                  <Input
                    value={description}
                    maxLength={200}
                    placeholder="What this project is for"
                    disabled={busy}
                    onChange={(event) => setDescription(event.target.value)}
                    onKeyDown={(event) => {
                      if (
                        event.key === "Enter" &&
                        !event.repeat &&
                        !event.nativeEvent.isComposing &&
                        event.nativeEvent.keyCode !== 229
                      )
                        void submit();
                    }}
                  />
                </Field>
              )}
              {error && <FieldError message={error} />}
            </div>
          )}
        </DialogBody>
        {step !== "sources" && (
          <DialogFooter>
            <Button variant="quiet" disabled={busy || picking} onClick={goBack}>
              Back
            </Button>
            <Button variant="primary" disabled={!ready || busy} onClick={() => void submit()}>
              {linking ? "Link repository" : "Create project"}
            </Button>
          </DialogFooter>
        )}
      </DialogContent>
    </Dialog>
  );
}
