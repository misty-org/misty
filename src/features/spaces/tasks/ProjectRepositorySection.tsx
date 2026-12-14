import { Download, FolderOpen, GitBranch, Play, Unlink } from "lucide-react";
import { useEffect, useState } from "react";
import { Button, SettingsRow, SettingsSection, notify } from "@misty/ui";
import { pickPaths } from "@/shared/lib/file_pick";
import { repositoryForgeAPI } from "@/features/agents/context-panel/repository_forge_api";
import {
  skillsAndProjectAPI,
  type MistyJsonConfig,
} from "@/features/agents/tools/skills_and_project_api";
import { tasksAPI } from "./tasks_api";
import { type SpaceProject } from "./task_types";
import {
  shortRepoName,
  useProjectCheckout,
  useProjectRepositoryStore,
} from "./project_repository_store";

export function ProjectRepositorySection({
  spaceId,
  project,
  manage,
  onChanged,
}: {
  spaceId: string;
  project: SpaceProject;
  manage: boolean;
  onChanged?: () => void;
}) {
  const checkout = useProjectCheckout(project.id);
  const setCheckout = useProjectRepositoryStore((state) => state.setCheckout);
  const clearCheckout = useProjectRepositoryStore((state) => state.clearCheckout);
  const [busy, setBusy] = useState(false);
  const [runningScript, setRunningScript] = useState<string | null>(null);
  const [mistyJson, setMistyJson] = useState<MistyJsonConfig | null>(null);

  useEffect(() => {
    if (!checkout) {
      setMistyJson(null);
      return;
    }
    let cancelled = false;
    void skillsAndProjectAPI
      .readMistyJson(checkout)
      .then((cfg) => {
        if (!cancelled) setMistyJson(cfg);
      })
      .catch(() => {
        if (!cancelled) setMistyJson(null);
      });
    return () => {
      cancelled = true;
    };
  }, [checkout]);

  const linkLocalFolder = async () => {
    setBusy(true);
    try {
      const [picked] = await pickPaths({ folders: true, title: "Choose a Git repository folder" });
      if (!picked) return;
      const info = await repositoryForgeAPI.remoteInfo(picked);
      if (manage) {
        await tasksAPI.updateProject(spaceId, project.id, {
          repository_url: info.url,
          repository_default_branch: info.defaultBranch,
        });
        onChanged?.();
      }
      setCheckout(project.id, info.root || picked);
      notify({ message: `Linked ${shortRepoName(info.url)}.` });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't link that repository.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const locateLocalFolder = async () => {
    setBusy(true);
    try {
      const [picked] = await pickPaths({ folders: true, title: "Locate local checkout" });
      if (!picked) return;
      setCheckout(project.id, picked);
      notify({ message: "Linked local checkout on this device." });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't locate that folder.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const cloneRepo = async () => {
    if (!project.repository_url) return;
    setBusy(true);
    try {
      const [parent] = await pickPaths({ folders: true, title: "Choose where to clone" });
      if (!parent) return;
      const cloned = await repositoryForgeAPI.clone(project.repository_url, parent);
      setCheckout(project.id, cloned);
      notify({ message: `Cloned to ${cloned}.` });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't clone that repository.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const unlinkRepo = async () => {
    setBusy(true);
    try {
      if (manage) {
        await tasksAPI.updateProject(spaceId, project.id, {
          repository_url: "",
          repository_default_branch: "",
        });
        onChanged?.();
      }
      clearCheckout(project.id);
      notify({ message: "Unlinked repository." });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : "Couldn't unlink repository.",
        tone: "error",
      });
    } finally {
      setBusy(false);
    }
  };

  const runScript = async (script: "setup" | "dev" | "settle") => {
    if (!checkout) return;
    setRunningScript(script);
    try {
      await skillsAndProjectAPI.runMistyJsonScript(checkout, script);
      notify({ message: `Ran misty.json ${script} script.` });
    } catch (cause) {
      notify({
        message: cause instanceof Error ? cause.message : `Couldn't run ${script} script.`,
        tone: "error",
      });
    } finally {
      setRunningScript(null);
    }
  };

  const scriptEntries = (["setup", "dev", "settle"] as const).filter(
    (name) => Boolean(mistyJson?.scripts?.[name]),
  );

  return (
    <SettingsSection title="Repository">
      <SettingsRow
        label="Shared repository"
        description={
          project.repository_url
            ? `${project.repository_url}${project.repository_default_branch ? ` (${project.repository_default_branch})` : ""}`
            : "Link a Git repository so everyone in this Space can clone it and browse issues, pull requests, and commits."
        }
      >
        <div className="flex items-center gap-2">
          {manage ? (
            <Button
              variant="secondary"
              icon={GitBranch}
              disabled={busy}
              onClick={() => void linkLocalFolder()}
            >
              {project.repository_url ? "Change" : "Link repository"}
            </Button>
          ) : null}
          {manage && project.repository_url ? (
            <Button
              variant="quiet"
              icon={Unlink}
              disabled={busy}
              onClick={() => void unlinkRepo()}
            >
              Unlink
            </Button>
          ) : null}
        </div>
      </SettingsRow>
      {project.repository_url || checkout ? (
        <SettingsRow
          label="Local checkout on this device"
          description={checkout ?? "Not cloned on this computer yet."}
        >
          <div className="flex items-center gap-2">
            {project.repository_url && !checkout ? (
              <Button
                variant="primary"
                icon={Download}
                disabled={busy}
                onClick={() => void cloneRepo()}
              >
                Clone
              </Button>
            ) : null}
            <Button
              variant="secondary"
              icon={FolderOpen}
              disabled={busy}
              onClick={() => void locateLocalFolder()}
            >
              {checkout ? "Change folder" : "Locate folder"}
            </Button>
          </div>
        </SettingsRow>
      ) : null}
      {scriptEntries.map((name) => (
        <SettingsRow
          key={name}
          label={`misty.json · ${name}`}
          description={mistyJson?.scripts?.[name] ?? ""}
        >
          <Button
            variant="secondary"
            icon={Play}
            disabled={runningScript !== null}
            onClick={() => void runScript(name)}
          >
            {runningScript === name ? "Running…" : "Run"}
          </Button>
        </SettingsRow>
      ))}
    </SettingsSection>
  );
}
