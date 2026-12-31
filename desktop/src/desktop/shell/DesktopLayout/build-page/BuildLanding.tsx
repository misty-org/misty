import { useEffect, useState } from "react";
import { FolderPlus, Hammer, Plus } from "lucide-react";
import { useNavigate } from "react-router-dom";
import { Button, ButtonStack, EmptyState } from "@misty-ui/desktop";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { AddProjectDialog } from "./AddProjectDialog";
import { buildThreadPath, useBuildThreads, useBuildThreadsState } from "./buildThreads";
import { startDefaultBuildThread } from "./startDefaultThread";
import { useRepositoryRegistry, type LocalRepositoryEntry } from "./repositoryRegistry";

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
    const created = startDefaultBuildThread({ account, scope, repo });
    navigate(buildThreadPath(created.id), { replace: true });
    return created;
  };

  if (resumeThread) return null;

  const firstRepo = repos[0];
  return (
    <div className="flex h-full min-h-0 flex-1 flex-col items-center justify-center gap-4 overflow-y-auto p-6">
      <AddProjectDialog
        open={adding}
        account={account}
        scope={scope}
        onClose={() => setAdding(false)}
        onAdded={(repo) => startIn(repo)}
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
