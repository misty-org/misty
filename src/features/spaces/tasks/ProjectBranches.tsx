import { useCallback, useEffect, useMemo, useState } from "react";
import { GitBranch } from "lucide-react";
import {
  Button,
  DiffFileList,
  DiffView,
  EmptyState,
  ErrorState,
  FramedBar,
  FramedPage,
  ListRow,
  PaneLoading,
  SearchablePicker,
  notify,
  useConfirmDelete,
  type DiffComment,
  type DiffHunkAction,
  type DiffLineRef,
} from "@misty/ui";
import { invoke } from "@/native/invoke";
import { useUserStore } from "@/features/account/core";
import { agentAccountId } from "@/features/agents";
import { ArtifactVersionPanel } from "@/features/spaces/artifacts/ArtifactsPage";
import type { ProjectPartProps } from "./project_ports";
import { PersonOrAgentFace, useTaskPeople } from "./TaskFace";
import { tasksAPI } from "./tasks_api";
import type { SpaceEvent } from "@/features/spaces/api/dto/core";
import { spaceTaskEvent } from "@/features/spaces/list/apply_realtime_event";

import {
  fullFormat,
  splitPatch,
  timeFormat,
  type BranchComment,
  type BranchDiff,
  type LiveFile,
  type Load,
  type PresenceLine,
  type PointerFile,
  type RepoView,
} from "./project_branch_types";
import { LiveChanges, WorkingNow } from "./ProjectLiveChanges";

export function ProjectBranches({ spaceId, projectId }: ProjectPartProps) {
  const people = useTaskPeople(spaceId);
  const userId = useUserStore((state) => state.me?.id ?? "");
  const [load, setLoad] = useState<Load>({ kind: "loading" });
  const [branch, setBranch] = useState<string | null>(null);
  const [diff, setDiff] = useState<BranchDiff | null>(null);
  const [diffTick, setDiffTick] = useState(0);
  const [patchError, setPatchError] = useState<string | null>(null);
  const [openFile, setOpenFile] = useState<string | undefined>();
  const [busy, setBusy] = useState(false);
  const [artifact, setArtifact] = useState<PointerFile | null>(null);
  const { confirm, dialog } = useConfirmDelete();

  const open = useCallback(
    async (parent?: string) => {
      setLoad({ kind: "loading" });
      try {
        const repo = await invoke<RepoView | null>("project_repo_open", {
          projectId,
          parent: parent ?? null,
          name: null,
        });
        setLoad(repo ? { kind: "ready", repo } : { kind: "none" });
      } catch (error) {
        setLoad({ kind: "failed", message: String(error) });
      }
    },
    [projectId],
  );

  useEffect(() => {
    void open();
  }, [open]);

  const branches = load.kind === "ready" ? load.repo.branches : [];
  const shown =
    branch && branches.some((item) => item.name === branch)
      ? branch
      : (branches.find((item) => item.mine)?.name ?? branches[0]?.name ?? null);
  const current = branches.find((item) => item.name === shown);

  useEffect(() => {
    if (!shown) return;
    let live = true;
    setDiff(null);
    setPatchError(null);
    invoke<BranchDiff>("project_repo_diff", {
      projectId,
      branch: shown,
      base: null,
    })
      .then((found) => live && setDiff(found))
      .catch((error) => live && setPatchError(String(error)));
    return () => {
      live = false;
    };
  }, [projectId, shown, load, diffTick]);

  const files = useMemo(() => (diff ? splitPatch(diff.patch) : []), [diff]);

  const [presence, setPresence] = useState<PresenceLine[]>([]);
  const [live, setLive] = useState<LiveFile[]>([]);
  const [liveTick, setLiveTick] = useState(0);
  const [commentTick, setCommentTick] = useState(0);
  const [rulesTick, setRulesTick] = useState(0);
  useEffect(() => {
    const listen = (raw: Event) => {
      const event = (raw as CustomEvent<SpaceEvent>).detail;
      if (event?.entity_id !== projectId) return;
      if (event.type === "project.live") setLiveTick((tick) => tick + 1);
      if (event.type === "project.comment") setCommentTick((tick) => tick + 1);
      if (event.type === "project.rules") setRulesTick((tick) => tick + 1);
    };
    window.addEventListener(spaceTaskEvent, listen);
    return () => window.removeEventListener(spaceTaskEvent, listen);
  }, [projectId]);
  useEffect(() => {
    let current = true;
    invoke<PresenceLine[]>("project_live_presence", { projectId })
      .then((found) => current && setPresence(found.filter((line) => line.user_id !== userId)))
      .catch(() => current && setPresence([]));
    return () => {
      current = false;
    };
  }, [projectId, liveTick, userId]);
  useEffect(() => {
    if (!shown || shown === "main") return setLive([]);
    let current = true;
    invoke<LiveFile[]>("project_live_changes", { projectId, branch: shown })
      .then((found) => current && setLive(found))
      .catch(() => current && setLive([]));
    return () => {
      current = false;
    };
  }, [projectId, shown, liveTick, load]);

  const [comments, setComments] = useState<BranchComment[]>([]);
  useEffect(() => {
    if (!shown) return setComments([]);
    let current = true;
    invoke<BranchComment[]>("project_comments_list", { projectId, branch: shown })
      .then((found) => current && setComments(found))
      .catch(() => current && setComments([]));
    return () => {
      current = false;
    };
  }, [projectId, shown, commentTick]);

  const [mirror, setMirror] = useState("");
  useEffect(() => {
    let current = true;
    tasksAPI
      .projectRules(spaceId, projectId)
      .then((rules) => current && setMirror(rules.mirror_url))
      .catch(() => current && setMirror(""));
    return () => {
      current = false;
    };
  }, [spaceId, projectId, rulesTick]);

  const pickFolder = async () => {
    const parent = await invoke<string | null>("project_parent_pick", {
      account: agentAccountId(),
    });
    if (parent) await open(parent);
  };

  const act = async (command: string, failed: string, extra: Record<string, unknown> = {}) => {
    if (!current) return;
    setBusy(true);
    try {
      await invoke(command, { projectId, branch: current.name, ...extra });
      await open();
    } catch (error) {
      notify({ message: `${failed}: ${String(error)}`, tone: "error" });
    } finally {
      setBusy(false);
    }
  };
  const push = () => act("project_repo_push", "Couldn't push the branch");
  const catchUp = () => act("project_repo_catch_up", "Couldn't catch up with main");
  const approve = () => act("project_repo_approve", "Couldn't approve the branch");
  const merge = () => act("project_repo_merge", "Couldn't merge into main");

  const pushMirror = async () => {
    if (!current) return;
    setBusy(true);
    try {
      await invoke("project_mirror_push", { spaceId, projectId, branch: current.name });
      notify({ message: `Pushed ${current.name} to the mirror` });
    } catch (error) {
      notify({ message: `Couldn't push to the mirror: ${String(error)}`, tone: "error" });
    } finally {
      setBusy(false);
    }
  };

  const [approvals, setApprovals] = useState<{ count: number; by: string[] } | null>(null);
  useEffect(() => {
    if (!shown || shown === "main") return setApprovals(null);
    let live = true;
    invoke<{ count: number; by: string[] }>("project_repo_approvals", { projectId, branch: shown })
      .then((found) => live && setApprovals(found))
      .catch(() => live && setApprovals(null));
    return () => {
      live = false;
    };
  }, [projectId, shown, load]);

  const nameOf = (id: string) =>
    people.members.find((member) => member.user_id === id)?.name ?? "Someone";

  const commentsFor = (path: string): DiffComment[] =>
    comments
      .filter((comment) => comment.path === path)
      .map((comment) => ({
        id: String(comment.id),
        at: { side: comment.side, line: comment.line },
        name: nameOf(comment.author),
        face: <PersonOrAgentFace userId={comment.author} people={people} size="lg" />,
        time: timeFormat.format(new Date(comment.created_at)),
        timeFull: fullFormat.format(new Date(comment.created_at)),
        dateTime: comment.created_at,
        text: comment.text,
      }));

  const commentOn = (path: string) => (at: DiffLineRef, text: string) => {
    if (!shown) return;
    const start = comments.find(
      (comment) =>
        comment.reply_to === null &&
        comment.path === path &&
        comment.side === at.side &&
        comment.line === at.line,
    );
    invoke("project_comment_add", {
      projectId,
      branch: shown,
      path,
      side: at.side,
      line: at.line,
      text,
      replyTo: start?.id ?? null,
    })
      .then(() => setCommentTick((tick) => tick + 1))
      .catch((error) =>
        notify({ message: `Couldn't keep the comment: ${String(error)}`, tone: "error" }),
      );
  };

  const changeHunk = async (path: string, hunk: number, action: "accept" | "revert") => {
    if (!current) return;
    await invoke("project_repo_hunk", {
      projectId,
      branch: current.name,
      path,
      hunk,
      action,
    });
    setDiffTick((tick) => tick + 1);
  };

  const hunkActions = (path: string): DiffHunkAction[] | undefined =>
    diff?.working && current?.mine
      ? [
          {
            label: "Accept",
            variant: "secondary",
            onSelect: (hunk) =>
              void changeHunk(path, hunk, "accept").then(
                () => notify({ message: "Staged for the branch's next commit" }),
                (error) =>
                  notify({
                    message: `Couldn't accept the change: ${String(error)}`,
                    tone: "error",
                  }),
              ),
          },
          {
            label: "Revert",
            variant: "quiet",
            onSelect: (hunk) =>
              void confirm({
                title: "Revert this change?",
                what: `These lines of ${path} go back to how they are on main. This can't be undone.`,
                confirmLabel: "Revert",
                onConfirm: () => changeHunk(path, hunk, "revert"),
              }),
          },
        ]
      : undefined;

  const pointerOf = (path: string) => diff?.pointers.find((pointer) => pointer.path === path);

  const renderPointer = (file: { path: string }) => {
    const pointer = pointerOf(file.path);
    if (!pointer) return undefined;
    return (
      <ListRow
        label={file.path}
        description={`Artifact, version ${pointer.version}`}
        selected={artifact?.path === pointer.path}
        onOpen={() => setArtifact(pointer)}
      />
    );
  };

  const pointerReplacement = (path: string) => {
    const pointer = pointerOf(path);
    if (!pointer) return undefined;
    return (
      <div className="p-3">
        <Button variant="secondary" onClick={() => setArtifact(pointer)}>
          {`Open version ${pointer.version}`}
        </Button>
      </div>
    );
  };

  if (load.kind === "loading") return <PaneLoading label="Opening the repository" />;
  if (load.kind === "failed")
    return (
      <ErrorState
        title="The repository couldn't open"
        line={load.message}
        action={{ label: "Try again", onClick: () => void open() }}
      />
    );
  if (load.kind === "none")
    return (
      <EmptyState
        title="No clone on this computer"
        action={{ label: "Choose a folder", onClick: () => void pickFolder() }}
      />
    );

  const showLive = live.length > 0 && !diff?.working;

  return (
    <FramedPage
      autoSaveId="project-branches"
      header={
        <FramedBar
          start={
            <SearchablePicker
              label="Branch"
              icon={GitBranch}
              value={shown ?? ""}
              placeholder="No branches"
              options={branches.map((item) => ({ value: item.name, label: item.name }))}
              searchLabel="Search branches"
              emptyLabel="No branches match"
              onPick={(value) => {
                setBranch(value);
                setOpenFile(undefined);
                setArtifact(null);
              }}
              variant="quiet"
            />
          }
        >
          {current?.mine && current.behind > 0 ? (
            <Button variant="quiet" disabled={busy} onClick={() => void catchUp()}>
              Catch up with main
            </Button>
          ) : null}
          {mirror && current && (current.name === "main" || current.mine) ? (
            <Button variant="quiet" disabled={busy} onClick={() => void pushMirror()}>
              Push to mirror
            </Button>
          ) : null}
          {current?.mine ? (
            <Button variant="secondary" disabled={busy} onClick={() => void push()}>
              Push
            </Button>
          ) : null}
          {current && !current.mine && current.name !== "main" ? (
            <Button
              variant="secondary"
              widthOf={["Approve", "Approved"]}
              disabled={busy || Boolean(approvals?.by.includes(userId))}
              onClick={() => void approve()}
            >
              {approvals?.by.includes(userId) ? "Approved" : "Approve"}
            </Button>
          ) : null}
          {current && current.name !== "main" && current.ahead > 0 ? (
            <Button variant="primary" disabled={busy} onClick={() => void merge()}>
              Merge into main
            </Button>
          ) : null}
        </FramedBar>
      }
      end={
        artifact
          ? {
              id: "artifact",
              label: "Resize the artifact's details",
              width: 360,
              minWidth: 288,
              maxWidth: 560,
              narrow: "cover",
              content: (
                <ArtifactVersionPanel
                  spaceId={spaceId}
                  artifactId={artifact.id}
                  version={artifact.version}
                  onClose={() => setArtifact(null)}
                />
              ),
            }
          : null
      }
    >
      <div className="flex min-h-0 min-w-0 flex-1 flex-col">
        <WorkingNow
          presence={presence}
          nameOf={nameOf}
          onPick={(name) => {
            setBranch(name);
            setOpenFile(undefined);
          }}
        />
        {branches.length === 0 ? (
          <EmptyState title="No branches yet" />
        ) : showLive ? (
          <LiveChanges
            projectId={projectId}
            live={live}
            openFile={openFile}
            onOpenFile={setOpenFile}
            commentsFor={commentsFor}
            commentOn={commentOn}
          />
        ) : patchError ? (
          <ErrorState
            title="The changes couldn't load"
            line={patchError}
            action={{ label: "Try again", onClick: () => void open() }}
          />
        ) : diff === null ? (
          <PaneLoading label="Loading the changes" />
        ) : files.length === 0 ? (
          <EmptyState title="No changes from main" />
        ) : (
          <div className="min-h-0 flex-1 overflow-y-auto">
            <div className="grid gap-4 p-4">
              <DiffFileList
                files={files.map((item) => item.file).filter(Boolean)}
                selected={openFile}
                renderFile={renderPointer}
                onSelect={(path) => {
                  setOpenFile(path);
                  document
                    .getElementById(`diff-${projectId}-${path}`)
                    ?.scrollIntoView({ block: "start" });
                }}
              />
              {files.map((item) => {
                const path = item.file?.path ?? "";
                return (
                  <div key={item.index} id={`diff-${projectId}-${path || item.index}`}>
                    <DiffView
                      input={{ patch: item.part, path: item.file?.path }}
                      hunkActions={path ? hunkActions(path) : undefined}
                      comments={path ? commentsFor(path) : undefined}
                      onComment={path ? commentOn(path) : undefined}
                      replacement={path ? pointerReplacement(path) : undefined}
                    />
                  </div>
                );
              })}
            </div>
          </div>
        )}
      </div>
      {dialog}
    </FramedPage>
  );
}
