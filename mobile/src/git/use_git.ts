import { gitActionWords, runGitAction, type GitActionRequest } from "@misty/work/project/git_actions";
import type { ProjectAccessClient, ProjectGitActionPreview, ProjectGitMutationResult, ProjectGitRecoveryPoint } from "@misty/work/project/project_access";
import { create } from "zustand";
import { refreshOpen, unsavedIn } from "@/editor/documents";
import { projectAt } from "@/editor/projects";
import { reasonOf } from "@/model/reason";
import { projectChanged } from "./project_reads";

type Said = { text: string; error?: boolean; undo?: ProjectGitRecoveryPoint };
type State = { busy?: string; said?: Said; request?: GitActionRequest };

/** What Git is doing in each project. It outlives the page it was started from. */
const useGitStates = create<Record<string, State>>(() => ({}));
const put = (project: string, next: Partial<State>) => useGitStates.setState((state) => ({ [project]: { ...state[project], ...next } }));

type Done = { said: string; result?: ProjectGitMutationResult };
type Options = { name?: string; changesFiles?: boolean };

const settleFirst = "Save or discard your open edits in this project first.";

/** Does something with Git that needs no preview. Every page reads the project again, even after a failure. */
async function run(project: string, work: (access: ProjectAccessClient) => Promise<Done>, { name = "git", changesFiles }: Options = {}) {
  if (useGitStates.getState()[project]?.busy) return false;
  if (changesFiles && unsavedIn(project).length) {
    put(project, { said: { text: settleFirst, error: true } });
    return false;
  }
  put(project, { busy: name, said: undefined });
  try {
    const { said, result } = await work(projectAt(project));
    put(project, { said: said ? { text: said, undo: result?.recoveryPoint } : undefined });
    return true;
  } catch (error) {
    put(project, { said: { text: reasonOf(error), error: true } });
    return false;
  } finally {
    // A failed action may still have changed something.
    projectChanged(project);
    refreshOpen(project);
    put(project, { busy: undefined });
  }
}

/** The same from a sheet: what went wrong is thrown, to say it where the person pressed. */
async function runOrThrow(project: string, work: (access: ProjectAccessClient) => Promise<Done>, options?: Options) {
  if (await run(project, work, options)) return;
  const why = useGitStates.getState()[project]?.said;
  if (why?.error) put(project, { said: undefined });
  throw new Error(why?.error ? why.text : "Something else is still running in this project.");
}

async function undo(project: string, point: ProjectGitRecoveryPoint) {
  const preview = { kind: "undo", id: point.id } as const;
  try {
    const shown = await projectAt(project).gitPreviewAction(preview);
    // Things moved on since, so the person should see what Undo means now.
    if (shown.blocked || shown.token) put(project, { request: { preview } });
    else await run(project, (access) => runGitAction(access, { preview }), { name: "undo", changesFiles: shown.changesFiles });
  } catch (error) {
    put(project, { said: { text: reasonOf(error), error: true } });
  }
}

/** Previews, runs and undoes what Git does in one project. */
export function useGit(project: string) {
  const { busy, said, request } = useGitStates((state) => state[project]) ?? {};
  return {
    busy,
    said,
    request,
    /** Shows what an action will do, then runs it once the person agrees. */
    ask: (next: GitActionRequest | undefined) => put(project, { request: next }),
    /** Runs what the person looked at. What went wrong is thrown, to say it where they agreed. */
    confirm(asked: GitActionRequest, { token, changesFiles }: ProjectGitActionPreview) {
      const touches = changesFiles || gitActionWords(asked.preview).changesFiles;
      return runOrThrow(project, (access) => runGitAction(access, asked, token), { name: asked.preview.kind, changesFiles: touches });
    },
    run: (work: (access: ProjectAccessClient) => Promise<Done>, options?: Options) => run(project, work, options),
    runOrThrow: (work: (access: ProjectAccessClient) => Promise<Done>, options?: Options) => runOrThrow(project, work, options),
    undo: (point: ProjectGitRecoveryPoint) => undo(project, point),
    dismiss: () => put(project, { said: undefined }),
  };
}

export type Git = ReturnType<typeof useGit>;
