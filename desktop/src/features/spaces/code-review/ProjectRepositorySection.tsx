import { useEffect, useState } from "react";
import {
  Button,
  ConfirmDeleteDialog,
  SettingsRow,
  SettingsSection,
  Spinner,
  notify,
} from "@misty-ui/desktop";
import { useCheckoutPicker, useRepositoryKey } from "./useCheckoutPicker";
import type { MistyJsonConfig } from "@/features/agents/projectRepository";
import { projectRepositoryPort } from "./projectPorts";
import { LinkRepositoryDialog } from "@/features/spaces/tasks/NewTeamDialog";
import { saveProjectRepository } from "@/features/spaces/tasks/useTasks";
import { type SpaceTeam } from "@misty/work/tasks/taskTypes";
import { useProjectCheckout, useProjectRepositoryStore } from "./projectRepositoryStore";

export function ProjectRepositorySection(
  props: Parameters<typeof ScopedProjectRepositorySection>[0],
) {
  const key = useRepositoryKey(props.spaceId, props.team);
  return <ScopedProjectRepositorySection key={key} {...props} />;
}

function ScopedProjectRepositorySection({
  spaceId,
  team,
  manage,
  onChanged,
}: {
  spaceId: string;
  team: SpaceTeam;
  manage: boolean;
  onChanged?: () => void;
}) {
  const local = projectRepositoryPort.maybe();
  const checkout = useProjectCheckout(team.id);
  const { picking, cloneRepo, locateFolder } = useCheckoutPicker(team, local?.clone);
  const clearCheckout = useProjectRepositoryStore((state) => state.clearCheckout);
  const [linking, setLinking] = useState(false);
  const [unlinking, setBusy] = useState(false);
  const [reviewUnlink, setReviewUnlink] = useState(false);
  useEffect(() => setReviewUnlink(false), [manage, team.repository_url, team.revision, checkout]);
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
      return store.clearCheckout === clearCheckout && store.byProjectId[team.id] === checkout;
    };
    if (
      !reviewUnlink ||
      busy ||
      !current() ||
      !manage ||
      team.space_id !== spaceId ||
      !team.repository_url ||
      !Number.isSafeInteger(team.revision) ||
      team.revision < 1
    )
      throw Error("This team changed. Review its current repository before unlinking.");
    setBusy(true);
    try {
      await saveProjectRepository(spaceId, team.id, "", "", team.revision);
      if (!current()) return;
      if (checkout) clearCheckout(team.id);
      onChanged?.();
      notify({ message: "Unlinked repository." });
    } catch {
      throw Error("Couldn’t unlink the repository. Refresh the team and check your access.");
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
          team.repository_url
            ? `${team.repository_url}${team.repository_default_branch ? ` (${team.repository_default_branch})` : ""}`
            : "Link a Git repository so everyone in this Space can clone it and see its issues and pull requests."
        }
      >
        <div className="flex items-center gap-2">
          {manage ? (
            <Button variant="secondary" disabled={busy} onClick={() => setLinking(true)}>
              {team.repository_url ? "Change" : "Link repository"}
            </Button>
          ) : null}
          {manage && team.repository_url ? (
            <Button variant="danger" disabled={busy} onClick={() => setReviewUnlink(true)}>
              Unlink
            </Button>
          ) : null}
        </div>
      </SettingsRow>
      {local && (team.repository_url || checkout) ? (
        <SettingsRow
          label="Local checkout on this device"
          description={checkout ?? "Not cloned on this device yet."}
        >
          <div className="flex items-center gap-2">
            <Button variant="secondary" disabled={busy} onClick={() => void locateFolder()}>
              {checkout ? "Change folder" : "Locate folder"}
            </Button>
            {team.repository_url && !checkout ? (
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
      {reviewUnlink && manage && team.repository_url ? (
        <ConfirmDeleteDialog
          open
          onOpenChange={setReviewUnlink}
          title={"Unlink the repository from " + team.name + "?"}
          what="Everyone in this team loses the repository link. Files on your computer and the remote repository stay intact."
          confirmLabel="Unlink"
          onConfirm={unlinkRepo}
        />
      ) : null}
      {linking && manage ? (
        <LinkRepositoryDialog
          spaceId={spaceId}
          team={team}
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
