import { useEffect, useState } from "react";
import {
  Button,
  ConfirmDeleteDialog,
  SettingsRow,
  SettingsSection,
  Spinner,
  notify,
} from "@misty/ui";
import { useCheckoutPicker, useRepositoryKey } from "./use_checkout_picker";
import type { MistyJsonConfig } from "@/features/agents/project_repository";
import { projectRepositoryPort } from "./project_ports";
import { LinkRepositoryDialog } from "./NewProjectDialog";
import { saveProjectRepository } from "./use_tasks";
import { type SpaceProject } from "@misty/work/tasks/task_types";
import { useProjectCheckout, useProjectRepositoryStore } from "./project_repository_store";

export function ProjectRepositorySection(
  props: Parameters<typeof ScopedProjectRepositorySection>[0],
) {
  const key = useRepositoryKey(props.spaceId, props.project);
  return <ScopedProjectRepositorySection key={key} {...props} />;
}

function ScopedProjectRepositorySection({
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
  const local = projectRepositoryPort.maybe();
  const checkout = useProjectCheckout(project.id);
  const { picking, cloneRepo, locateFolder } = useCheckoutPicker(project, local?.clone);
  const clearCheckout = useProjectRepositoryStore((state) => state.clearCheckout);
  const [linking, setLinking] = useState(false);
  const [unlinking, setBusy] = useState(false);
  const [reviewUnlink, setReviewUnlink] = useState(false);
  useEffect(
    () => setReviewUnlink(false),
    [manage, project.repository_url, project.revision, checkout],
  );
  const busy = picking || unlinking;
  const [runningScript, setRunningScript] = useState<string | null>(null);
  const [readConfig, setReadConfig] = useState<{
    checkout: string;
    config: MistyJsonConfig;
  } | null>(null);
  // Never show commands from an earlier checkout while the new manifest is loading.
  const mistyJson = readConfig?.checkout === checkout ? readConfig?.config : undefined;

  useEffect(() => {
    if (!checkout || !local) {
      setReadConfig(null);
      return;
    }
    let cancelled = false;
    void local
      .readMistyJson(checkout)
      .then((cfg) => {
        if (!cancelled) setReadConfig(cfg ? { checkout, config: cfg } : null);
      })
      .catch(() => {
        if (!cancelled) setReadConfig(null);
      });
    return () => {
      cancelled = true;
    };
  }, [checkout, local]);

  const unlinkRepo = async () => {
    const current = () => {
      const store = useProjectRepositoryStore.getState();
      return store.clearCheckout === clearCheckout && store.byProjectId[project.id] === checkout;
    };
    if (
      !reviewUnlink ||
      busy ||
      !current() ||
      !manage ||
      project.space_id !== spaceId ||
      !project.repository_url ||
      !Number.isSafeInteger(project.revision) ||
      project.revision < 1
    )
      throw Error("This project changed. Review its current repository before unlinking.");
    setBusy(true);
    try {
      await saveProjectRepository(spaceId, project.id, "", "", project.revision);
      if (!current()) return;
      if (checkout) clearCheckout(project.id);
      onChanged?.();
      notify({ message: "Unlinked repository." });
    } catch {
      throw Error("Couldn’t unlink the repository. Refresh the project and check your access.");
    } finally {
      setBusy(false);
    }
  };

  const runScript = async (script: "setup" | "dev" | "settle") => {
    if (!local || !checkout || runningScript || !mistyJson?.scripts[script]) return;
    setRunningScript(script);
    try {
      await local.runMistyJsonScript(checkout, script);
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

  const scriptEntries = (["setup", "dev", "settle"] as const).filter((name) =>
    Boolean(mistyJson?.scripts?.[name]),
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
            <Button variant="secondary" disabled={busy} onClick={() => setLinking(true)}>
              {project.repository_url ? "Change" : "Link repository"}
            </Button>
          ) : null}
          {manage && project.repository_url ? (
            <Button variant="danger" disabled={busy} onClick={() => setReviewUnlink(true)}>
              Unlink
            </Button>
          ) : null}
        </div>
      </SettingsRow>
      {local && (project.repository_url || checkout) ? (
        <SettingsRow
          label="Local checkout on this device"
          description={checkout ?? "Not cloned on this device yet."}
        >
          <div className="flex items-center gap-2">
            <Button variant="secondary" disabled={busy} onClick={() => void locateFolder()}>
              {checkout ? "Change folder" : "Locate folder"}
            </Button>
            {project.repository_url && !checkout ? (
              <Button variant="primary" disabled={busy} onClick={() => void cloneRepo()}>
                Clone
              </Button>
            ) : null}
          </div>
        </SettingsRow>
      ) : null}
      {scriptEntries.map((name) => (
        <SettingsRow
          key={name}
          label={`misty.json ${name}`}
          description={mistyJson?.scripts?.[name] ?? ""}
        >
          <Button
            variant="secondary"
            aria-label={`Run ${name} script`}
            aria-busy={runningScript === name}
            disabled={runningScript !== null || busy}
            onClick={() => void runScript(name)}
          >
            {runningScript === name ? <Spinner label={`Running ${name}`} /> : "Run"}
          </Button>
        </SettingsRow>
      ))}
      {reviewUnlink && manage && project.repository_url ? (
        <ConfirmDeleteDialog
          open
          onOpenChange={setReviewUnlink}
          title={"Unlink the repository from " + project.name + "?"}
          what="Everyone in this project loses the repository link. Files on your computer and the remote repository stay intact."
          confirmLabel="Unlink repository"
          onConfirm={unlinkRepo}
        />
      ) : null}
      {linking && manage ? (
        <LinkRepositoryDialog
          spaceId={spaceId}
          project={project}
          onClose={() => setLinking(false)}
          onLinked={() => {
            setLinking(false);
            onChanged?.();
          }}
        />
      ) : null}
    </SettingsSection>
  );
}
