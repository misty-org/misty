import { ArrowLeft, FolderOpen, FolderPlus, GitBranch, Link2, Search } from "lucide-react";
import { useEffect, useMemo, useState } from "react";
import {
  Button,
  Dialog,
  DialogContent,
  DialogTitle,
  FieldError,
  IconButton,
  Input,
  Kbd,
  Text,
  notify,
  useTouch,
} from "@misty/ui";
import { pickPaths } from "@/shared/lib/file_pick";
import { repositoryForgeAPI } from "@/features/agents/project_repository";
import { addGettingStarted } from "./getting_started";
import { saveProjectRepository } from "./use_tasks";
import { tasksAPI } from "./tasks_api";
import type { SpaceProject } from "./task_types";
import { shortRepoName, useProjectRepositoryStore } from "./project_repository_store";

type SourceStep = "sources" | "blank" | "local" | "url" | "github";

interface SourceOption {
  id: Exclude<SourceStep, "sources">;
  title: string;
  description: string;
  icon: typeof FolderPlus;
}

function normalizeGithubRepo(raw: string): { url: string; suggestedName: string } | null {
  const cleaned = raw
    .trim()
    .replace(/^https?:\/\/github\.com\//i, "")
    .replace(/^git@github\.com:/i, "")
    .replace(/\.git$/i, "")
    .replace(/^\/+|\/+$/g, "");
  const parts = cleaned.split("/").filter(Boolean);
  if (
    parts.length !== 2 ||
    parts.some((part) => !/^[a-z0-9_.-]+$/i.test(part) || /^\.{1,2}$/.test(part))
  )
    return null;
  return {
    url: `https://github.com/${parts[0]}/${parts[1]}.git`,
    suggestedName: parts[1],
  };
}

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
  return <ProjectSourceDialog {...props} />;
}

export function LinkRepositoryDialog(props: LinkRepositoryProps) {
  if (!props.project.can_manage) return null;
  return <ProjectSourceDialog {...props} />;
}

function ProjectSourceDialog(props: CreateProjectProps | LinkRepositoryProps) {
  const { spaceId, onClose } = props;
  const linking = "project" in props;
  const touch = useTouch();
  const [step, setStep] = useState<SourceStep>("sources");
  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);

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

  const sources = useMemo<SourceOption[]>(() => {
    const all: SourceOption[] = [
      {
        id: "blank",
        title: "New project",
        description: "Start a new Space project from a name",
        icon: FolderPlus,
      },
      ...(!touch
        ? [
            {
              id: "local" as const,
              title: "Local folder",
              description: "Choose a local repository and share its remote with your Space",
              icon: FolderOpen,
            },
          ]
        : []),
      {
        id: "url",
        title: "Git URL",
        description: "Paste an HTTPS or SSH remote URL",
        icon: Link2,
      },
      {
        id: "github",
        title: "GitHub repository",
        description: "Enter a GitHub repository as owner/repo",
        icon: GitBranch,
      },
    ];
    const available = linking ? all.filter((item) => item.id !== "blank") : all;
    const q = query.trim().toLowerCase();
    if (!q) return available;
    return available.filter(
      (item) => item.title.toLowerCase().includes(q) || item.description.toLowerCase().includes(q),
    );
  }, [linking, query, touch]);

  useEffect(() => {
    if (selectedIndex >= sources.length) {
      setSelectedIndex(Math.max(0, sources.length - 1));
    }
  }, [selectedIndex, sources.length]);

  const pickLocalFolder = async () => {
    setPicking(true);
    setError("");
    try {
      const [picked] = await pickPaths({ folders: true, title: "Choose a Git repository folder" });
      if (!picked) return;
      const info = await repositoryForgeAPI.remoteInfo(picked);
      setLocalFolder(info.root || picked);
      setLocalUrl(info.url);
      setRepoBranch(info.defaultBranch);
      if (!linking && !name.trim()) {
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

  const openSource = (id: Exclude<SourceStep, "sources">) => {
    setError("");
    setStep(id);
    if (id === "local" && !localFolder) {
      void pickLocalFolder();
    }
  };

  const goBack = () => {
    if (busy) return;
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
    if (!ready) return;
    setBusy(true);
    setError("");
    let project: SpaceProject;
    try {
      const trimmedBranch = step === "local" ? repoBranch.trim() : "";
      if (linking) {
        await saveProjectRepository(spaceId, props.project.id, effectiveRepoUrl, trimmedBranch);
        if (step === "local") setCheckout(props.project.id, localFolder);
        else if (props.project.repository_url !== effectiveRepoUrl)
          useProjectRepositoryStore.getState().clearCheckout(props.project.id);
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
    if (!busy) onClose();
  };

  const handleKeyDown = (event: React.KeyboardEvent) => {
    if (step === "sources") {
      if ((event.target as HTMLElement).tagName !== "INPUT") return;
      if (event.key === "ArrowDown") {
        event.preventDefault();
        setSelectedIndex((idx) => (sources.length ? (idx + 1) % sources.length : 0));
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        setSelectedIndex((idx) =>
          sources.length ? (idx - 1 + sources.length) % sources.length : 0,
        );
      } else if (event.key === "Enter" && sources[selectedIndex]) {
        event.preventDefault();
        openSource(sources[selectedIndex].id);
      }
      return;
    }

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
        hideClose
        placement="top"
        className="gap-0 overflow-hidden p-0"
        onKeyDown={handleKeyDown}
      >
        <DialogTitle className="sr-only">{stepTitle}</DialogTitle>

        {/* Top search / step bar */}
        <div className="flex items-center gap-2 border-b border-charcoal-border px-4 py-3">
          {step === "sources" ? (
            <>
              <Search className="size-4 shrink-0 text-cream-muted" aria-hidden="true" />
              <input
                type="text"
                value={query}
                autoFocus
                placeholder={linking ? "Search repository sources…" : "Search…"}
                aria-label={linking ? "Search repository sources" : "Search project sources"}
                onChange={(event) => {
                  setQuery(event.target.value);
                  setSelectedIndex(0);
                }}
                className="min-w-0 flex-1 bg-transparent text-control text-cream-bright placeholder:text-cream-muted focus:outline-none"
              />
            </>
          ) : (
            <>
              <IconButton label="Back to sources" size="sm" onClick={goBack}>
                <ArrowLeft />
              </IconButton>
              <Text as="span" bare size="control" weight="semibold" tone="bright">
                {stepTitle}
              </Text>
            </>
          )}
        </div>

        {/* Body */}
        {step === "sources" ? (
          <div className="p-2.5">
            <Text as="div" bare size="meta" tone="muted" className="px-2.5 pt-1 pb-1.5 font-medium">
              {linking ? `Link repository to ${props.project.name}` : "Sources"}
            </Text>
            <div
              role="listbox"
              aria-label={linking ? "Repository sources" : "Project sources"}
              className="grid gap-0.5"
            >
              {sources.length === 0 && (
                <Text tone="muted" className="p-2.5">
                  No matching sources
                </Text>
              )}
              {sources.map((item, idx) => {
                const Icon = item.icon;
                const active = idx === selectedIndex;
                return (
                  <button
                    key={item.id}
                    type="button"
                    role="option"
                    aria-selected={active}
                    onMouseEnter={() => setSelectedIndex(idx)}
                    onClick={() => openSource(item.id)}
                    className={`flex w-full items-start gap-3 rounded-lg px-2.5 py-2.5 text-left transition-colors ${
                      active ? "bg-row-hover" : "hover:bg-row-hover"
                    }`}
                  >
                    <Icon className="mt-0.5 size-4 shrink-0 text-cream-muted" aria-hidden="true" />
                    <span className="min-w-0">
                      <Text as="span" bare size="control" weight="medium" className="block">
                        {item.title}
                      </Text>
                      <Text as="span" bare size="meta" tone="muted" className="mt-0.5 block">
                        {item.description}
                      </Text>
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        ) : (
          <div className="flex flex-col gap-4 p-4">
            {step === "local" ? (
              <div className="flex items-center justify-between gap-3 border-b border-charcoal-border pb-3">
                <div className="min-w-0">
                  <Text as="div" bare size="meta" tone="muted">
                    Selected folder
                  </Text>
                  <Text as="div" bare size="control" className="mt-0.5 truncate font-mono">
                    {localFolder || "No folder chosen yet"}
                  </Text>
                  {localUrl ? (
                    <Text as="div" bare size="meta" tone="muted" className="mt-0.5 truncate">
                      {shortRepoName(localUrl)}
                      {repoBranch ? ` · ${repoBranch}` : ""}
                    </Text>
                  ) : null}
                </div>
                <Button
                  variant="secondary"
                  size="sm"
                  icon={FolderOpen}
                  disabled={picking || busy}
                  onClick={() => void pickLocalFolder()}
                >
                  {localFolder ? "Change" : "Browse…"}
                </Button>
              </div>
            ) : null}

            {step === "url" ? (
              <div className="grid gap-1.5">
                <Text as="label" bare size="meta" tone="muted">
                  Git URL
                </Text>
                <Input
                  aria-label="Git URL"
                  value={repoUrl}
                  autoFocus
                  placeholder="https://github.com/org/repo.git or git@github.com:org/repo.git"
                  disabled={busy}
                  onChange={(event) => {
                    setRepoUrl(event.target.value);
                    setError("");
                  }}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") void submit();
                  }}
                />
              </div>
            ) : null}

            {step === "github" ? (
              <div className="grid gap-1.5">
                <Text as="label" bare size="meta" tone="muted">
                  GitHub repository
                </Text>
                <Input
                  aria-label="GitHub repository"
                  value={githubSlug}
                  autoFocus
                  placeholder="owner/repo (e.g. misty-org/misty)"
                  disabled={busy}
                  onChange={(event) => {
                    setGithubSlug(event.target.value);
                    setError("");
                  }}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") void submit();
                  }}
                />
              </div>
            ) : null}

            {!linking && (
              <div className="grid gap-1.5">
                <Text as="label" bare size="meta" tone="muted">
                  Project name{step === "url" || step === "github" ? " (optional)" : ""}
                </Text>
                <Input
                  value={name}
                  maxLength={80}
                  autoFocus={step === "blank" || step === "local"}
                  placeholder={
                    step === "url" || step === "github"
                      ? effectiveName || "Defaults to repository name"
                      : "e.g. Mobile App"
                  }
                  disabled={busy}
                  onChange={(event) => {
                    setName(event.target.value);
                    setError("");
                  }}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") void submit();
                  }}
                />
              </div>
            )}

            {step === "blank" ? (
              <div className="grid gap-1.5">
                <Text as="label" bare size="meta" tone="muted">
                  Description (optional)
                </Text>
                <Input
                  value={description}
                  maxLength={200}
                  placeholder="What this project is for"
                  disabled={busy}
                  onChange={(event) => setDescription(event.target.value)}
                  onKeyDown={(event) => {
                    if (event.key === "Enter") void submit();
                  }}
                />
              </div>
            ) : null}

            {error ? <FieldError message={error} /> : null}
          </div>
        )}

        {/* Footer */}
        <div className="flex flex-wrap items-center justify-between gap-2 border-t border-charcoal-border px-4 py-2.5 text-meta text-cream-muted">
          {step === "sources" ? (
            <div className="flex flex-wrap items-center gap-3">
              <span className="inline-flex items-center gap-1">
                <Kbd>↑</Kbd>
                <Kbd>↓</Kbd> Navigate
              </span>
              <span className="inline-flex items-center gap-1">
                <Kbd>Enter</Kbd> Select
              </span>
              <span className="inline-flex items-center gap-1">
                <Kbd>Esc</Kbd> Close
              </span>
            </div>
          ) : (
            <>
              <span className="inline-flex items-center gap-1">
                <Kbd>Esc</Kbd> Close
              </span>
              <div className="flex items-center gap-2">
                <Button variant="quiet" size="sm" disabled={busy} onClick={goBack}>
                  Back
                </Button>
                <Button
                  variant="primary"
                  size="sm"
                  disabled={!ready || busy}
                  onClick={() => void submit()}
                >
                  {linking ? "Link repository" : "Create project"}
                </Button>
              </div>
            </>
          )}
        </div>
      </DialogContent>
    </Dialog>
  );
}
