import { useEffect, useState } from "react";
import { FolderPlus, Hammer, Plus } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { Button, ButtonStack, EmptyState } from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { AddProjectDialog } from "./AddProjectDialog";
import {
  buildThreadPath,
  createBuildThread,
  useBuildThreads,
  useBuildThreadsState,
} from "./build_threads";
import { useRepositoryRegistry, type LocalRepositoryEntry } from "./repository_registry";

export function BuildLanding({ account, scope }: { account: string; scope: string }) {
  const navigate = useNavigate();
  const desktop = hasTauriInternals();
  const state = useBuildThreadsState(scope);
  const threads = useBuildThreads(scope);
  const repos = useRepositoryRegistry(scope).filter((repo) => !repo.hidden);
  const [adding, setAdding] = useState(false);

  const resumeThread =
    (state.lastThreadId ? threads.find((t) => t.id === state.lastThreadId) : undefined) ??
    threads[0];

  useEffect(() => {
    if (resumeThread) {
      navigate(buildThreadPath(resumeThread.id), { replace: true });
    }
  }, [navigate, resumeThread]);

  const startIn = (repo: LocalRepositoryEntry) => {
    const created = createBuildThread(scope, {
      folderId: repo.id,
      folderPath: repo.path,
      worktreeMode: "local",
    });
    navigate(buildThreadPath(created.id), { replace: true });
  };

  if (resumeThread) return null;

  const firstRepo = repos[0];
  return (
    <div className="flex h-full min-h-0 flex-1 flex-col items-center justify-center gap-4 p-6">
      <AddProjectDialog
        open={adding}
        account={account}
        scope={scope}
        onClose={() => setAdding(false)}
        onAdded={startIn}
      />
      <EmptyState
        inline
        icon={Hammer}
        title={firstRepo ? "Start a thread" : "Open a folder to start building"}
        line={
          firstRepo
            ? `Pick ${firstRepo.name} or add another folder to talk to an agent, review diffs, and run commands.`
            : "Add a local folder or clone a Git repository to start building with coding agents."
        }
        explain
      />
      {desktop ? (
        <ButtonStack row>
          {firstRepo ? (
            <Button variant="primary" icon={Plus} onClick={() => startIn(firstRepo)}>
              New thread in {firstRepo.name}
            </Button>
          ) : null}
          <Button
            variant={firstRepo ? "secondary" : "primary"}
            icon={FolderPlus}
            onClick={() => setAdding(true)}
          >
            Add project
          </Button>
        </ButtonStack>
      ) : null}
    </div>
  );
}
