import { useCallback, useEffect, useRef, useState } from "react";
import { Download, Pencil, Plus, Trash2, Upload } from "lucide-react";
import {
  Badge,
  Button,
  ConfirmDeleteDialog,
  FileInput,
  ListRow,
  MenuItem,
  RowGroupStack,
  SettingsRow,
  SettingsSection,
  Switch,
  Text,
  notify,
} from "@misty-ui/desktop";
import { hasTauriInternals } from "@shared/platform/tauri";
import { errorText } from "@shared/lib/format";
import {
  applyTeamSkillToComputer,
  loadInstalledLocalSkillIds,
  parseTeamSkillMarkdown,
  stageTeamMcpServerLocally,
  syncSpaceTeamExtensionsToComputer,
  teamSkillLocalId,
} from "@features/settings/extensions/teamExtensions";
import { mcpAPI } from "@features/agents/engine-config/mcp";
import {
  useTeamEnvStore,
  type SpaceTeamMcpServer,
  type SpaceTeamMcpServerInput,
  type SpaceTeamSkill,
  type SpaceTeamSkillInput,
} from "@features/spaces/team-environment";
import { LocalMcpKeyDialog, TeamMcpServerDialog } from "./TeamMcpDialogs";
import { TeamMcpServersSection } from "./TeamMcpServersSection";
import { skillToDraft, TeamSkillDialog, type TeamSkillDraft } from "./TeamSkillDialog";

const EMPTY_SKILL_DRAFT: TeamSkillDraft = {
  slug: "",
  name: "",
  description: "",
  version: "1.0.0",
  content_markdown: "",
  enabled: true,
};

export function TeamExtensionsPanel({
  spaceId,
  spaceName,
  canEdit,
  skills,
  mcpServers,
}: {
  spaceId: string;
  spaceName: string;
  canEdit: boolean;
  skills: SpaceTeamSkill[];
  mcpServers: SpaceTeamMcpServer[];
}) {
  const native = hasTauriInternals();
  const uploadInputRef = useRef<HTMLInputElement>(null);

  const [installedSkillIds, setInstalledSkillIds] = useState<Set<string>>(() => new Set());
  const [stagedMcpNames, setStagedMcpNames] = useState<Set<string>>(() => new Set());
  const [busyId, setBusyId] = useState<string | null>(null);
  const [syncingAll, setSyncingAll] = useState(false);

  const [skillDialogOpen, setSkillDialogOpen] = useState(false);
  const [skillDialogReadOnly, setSkillDialogReadOnly] = useState(false);
  const [skillDraft, setSkillDraft] = useState<TeamSkillDraft | null>(null);
  const [deleteSkillTarget, setDeleteSkillTarget] = useState<SpaceTeamSkill | null>(null);

  const [mcpDialogOpen, setMcpDialogOpen] = useState(false);
  const [mcpEditTarget, setMcpEditTarget] = useState<SpaceTeamMcpServer | null>(null);
  const [deleteMcpTarget, setDeleteMcpTarget] = useState<SpaceTeamMcpServer | null>(null);
  const [localKeyServer, setLocalKeyServer] = useState<SpaceTeamMcpServer | null>(null);

  const refreshLocalState = useCallback(async () => {
    if (!native) return;
    const [skillIds, managed] = await Promise.all([
      loadInstalledLocalSkillIds(),
      mcpAPI.managedList().catch(() => ({ servers: [], disabledToolsByServer: {} })),
    ]);
    setInstalledSkillIds(skillIds);
    setStagedMcpNames(new Set(managed.servers.map((s) => s.name.toLowerCase())));
  }, [native]);

  useEffect(() => {
    void refreshLocalState();
  }, [refreshLocalState]);

  const handleMarkdownUpload = async (file: File | undefined) => {
    if (!file) return;
    try {
      const content = await file.text();
      const baseName = file.name.replace(/\.(md|markdown)$/i, "").trim() || "team-skill";
      const parsed = parseTeamSkillMarkdown(content, baseName, "", "1.0.0");
      setSkillDraft({
        slug: "",
        name: parsed.name || baseName,
        description: parsed.description,
        version: parsed.version || "1.0.0",
        content_markdown: content,
        enabled: true,
      });
      setSkillDialogReadOnly(false);
      setSkillDialogOpen(true);
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    }
  };

  const saveSkill = async (input: SpaceTeamSkillInput, existingId?: string) => {
    const store = useTeamEnvStore.getState();
    if (existingId) {
      await store.updateSkill(spaceId, existingId, input);
      notify({ message: `Updated Team skill "${input.name}".` });
    } else {
      await store.createSkill(spaceId, input);
      notify({ message: `Added Team skill "${input.name}".` });
    }
  };

  const toggleSkillEnabled = async (skill: SpaceTeamSkill, next: boolean) => {
    setBusyId(skill.id);
    try {
      await useTeamEnvStore.getState().updateSkill(spaceId, skill.id, {
        slug: skill.slug,
        name: skill.name,
        description: skill.description,
        version: skill.version,
        content_markdown: skill.content_markdown,
        files: skill.files,
        enabled: next,
      });
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    } finally {
      setBusyId(null);
    }
  };

  const applyOneSkill = async (skill: SpaceTeamSkill) => {
    setBusyId(skill.id);
    try {
      await applyTeamSkillToComputer(spaceId, skill);
      await refreshLocalState();
      notify({ message: `Applied "${skill.name}" to this computer.` });
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    } finally {
      setBusyId(null);
    }
  };

  const saveMcpServer = async (input: SpaceTeamMcpServerInput, existingId?: string) => {
    const store = useTeamEnvStore.getState();
    if (existingId) {
      await store.updateMcpServer(spaceId, existingId, input);
      notify({ message: `Updated Team MCP server "${input.name}".` });
    } else {
      await store.createMcpServer(spaceId, input);
      notify({ message: `Added Team MCP server "${input.name}".` });
    }
  };

  const toggleMcpEnabled = async (server: SpaceTeamMcpServer, next: boolean) => {
    setBusyId(server.id);
    try {
      await useTeamEnvStore.getState().updateMcpServer(spaceId, server.id, {
        name: server.name,
        description: server.description,
        transport: server.transport,
        command: server.command,
        args: server.args,
        url: server.url,
        env_keys: server.env_keys,
        headers_keys: server.headers_keys,
        disabled_tools: server.disabled_tools,
        enabled: next,
      });
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    } finally {
      setBusyId(null);
    }
  };

  const stageOneMcp = async (server: SpaceTeamMcpServer) => {
    setBusyId(server.id);
    try {
      const result = await stageTeamMcpServerLocally(server);
      await refreshLocalState();
      const missingCount = result.needsLocalKeys.length + result.needsLocalHeaders.length;
      notify({
        message:
          missingCount > 0
            ? `Staged "${server.name}" locally. Set your local keys to finish setup.`
            : `Staged "${server.name}" on this computer.`,
      });
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    } finally {
      setBusyId(null);
    }
  };

  const applyAllToComputer = async () => {
    if (!native || syncingAll) return;
    setSyncingAll(true);
    try {
      const report = await syncSpaceTeamExtensionsToComputer(spaceId, skills, mcpServers);
      await refreshLocalState();
      const applied = report.skillsApplied.length + report.mcpsStaged.length;
      const failed = report.skillsSkipped.length + report.mcpsSkipped.length;
      notify({
        message:
          applied > 0
            ? `Synced ${applied} team ${applied === 1 ? "item" : "items"} to this computer${failed > 0 ? ` (${failed} skipped)` : ""}.`
            : "No enabled Team skills or MCP servers to sync.",
      });
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    } finally {
      setSyncingAll(false);
    }
  };

  const enabledCount =
    skills.filter((s) => s.enabled).length + mcpServers.filter((m) => m.enabled).length;

  return (
    <RowGroupStack>
      {native && enabledCount > 0 ? (
        <SettingsSection title="This computer">
          <SettingsRow
            label="Sync Space tools locally"
            description={`Applies enabled Team skills into your local Hub and stages Team MCP server definitions from ${spaceName} without syncing credentials.`}
          >
            <Button
              size="md"
              variant="secondary"
              disabled={syncingAll}
              onClick={() => void applyAllToComputer()}
            >
              <Download aria-hidden="true" />
              Apply to this computer
            </Button>
          </SettingsRow>
        </SettingsSection>
      ) : null}

      <SettingsSection
        title="Team skills"
        description={`Shared Markdown skills published for members of ${spaceName}.`}
      >
        {canEdit ? (
          <SettingsRow
            label="Add a skill"
            description="Upload a SKILL.md file with frontmatter or author instructions directly."
          >
            <div className="flex items-center gap-2">
              <FileInput
                ref={uploadInputRef}
                accept=".md,.markdown,text/markdown,text/plain"
                onChange={(event) => {
                  const file = event.target.files?.[0];
                  event.target.value = "";
                  void handleMarkdownUpload(file);
                }}
              />
              <Button size="md" variant="secondary" onClick={() => uploadInputRef.current?.click()}>
                <Upload aria-hidden="true" />
                Upload Markdown
              </Button>
              <Button
                size="md"
                variant="primary"
                onClick={() => {
                  setSkillDraft(EMPTY_SKILL_DRAFT);
                  setSkillDialogReadOnly(false);
                  setSkillDialogOpen(true);
                }}
              >
                <Plus aria-hidden="true" />
                New skill
              </Button>
            </div>
          </SettingsRow>
        ) : null}

        {skills.length === 0 ? (
          <div className="px-2 py-2">
            <Text size="meta" tone="muted" wrap>
              No Team skills have been published in {spaceName} yet.
            </Text>
          </div>
        ) : (
          skills.map((skill) => {
            const installed = installedSkillIds.has(teamSkillLocalId(spaceId, skill.slug));
            const subtitle = [
              skill.description || skill.slug,
              `v${skill.version}`,
              installed ? "Applied on this computer" : undefined,
            ]
              .filter(Boolean)
              .join(", ");
            return (
              <ListRow
                key={skill.id}
                label={skill.name}
                description={subtitle}
                badge={
                  skill.enabled ? (
                    <Badge tone={installed ? "green" : undefined} variant="secondary">
                      {installed ? "Applied" : "Enabled"}
                    </Badge>
                  ) : (
                    <Badge variant="secondary">Disabled</Badge>
                  )
                }
                onOpen={() => {
                  setSkillDraft(skillToDraft(skill));
                  setSkillDialogReadOnly(!canEdit);
                  setSkillDialogOpen(true);
                }}
                trailing={
                  <>
                    {native && skill.enabled ? (
                      <Button
                        size="sm"
                        variant="secondary"
                        disabled={busyId === skill.id}
                        onClick={(event) => {
                          event.stopPropagation();
                          void applyOneSkill(skill);
                        }}
                      >
                        {installed ? "Update local" : "Apply"}
                      </Button>
                    ) : null}
                    {canEdit ? (
                      <Switch
                        aria-label={`Enable ${skill.name}`}
                        checked={skill.enabled}
                        disabled={busyId === skill.id}
                        onCheckedChange={(checked) =>
                          void toggleSkillEnabled(skill, checked === true)
                        }
                      />
                    ) : null}
                  </>
                }
                menu={
                  canEdit ? (
                    <>
                      <MenuItem
                        icon={Pencil}
                        label="Edit skill"
                        onSelect={() => {
                          setSkillDraft(skillToDraft(skill));
                          setSkillDialogReadOnly(false);
                          setSkillDialogOpen(true);
                        }}
                      />
                      <MenuItem
                        icon={Trash2}
                        label="Delete skill"
                        danger
                        onSelect={() => setDeleteSkillTarget(skill)}
                      />
                    </>
                  ) : undefined
                }
              />
            );
          })
        )}
      </SettingsSection>

      <TeamMcpServersSection
        spaceName={spaceName}
        canEdit={canEdit}
        native={native}
        mcpServers={mcpServers}
        stagedMcpNames={stagedMcpNames}
        busyId={busyId}
        onAdd={() => {
          setMcpEditTarget(null);
          setMcpDialogOpen(true);
        }}
        onEdit={(server) => {
          setMcpEditTarget(server);
          setMcpDialogOpen(true);
        }}
        onDelete={setDeleteMcpTarget}
        onToggleEnabled={(server, next) => void toggleMcpEnabled(server, next)}
        onStage={(server) => void stageOneMcp(server)}
        onConfigureLocalKeys={setLocalKeyServer}
      />

      <TeamSkillDialog
        open={skillDialogOpen}
        onOpenChange={setSkillDialogOpen}
        initial={skillDraft}
        readOnly={skillDialogReadOnly}
        onSubmit={saveSkill}
      />

      <TeamMcpServerDialog
        open={mcpDialogOpen}
        onOpenChange={setMcpDialogOpen}
        initial={mcpEditTarget}
        onSubmit={saveMcpServer}
      />

      <LocalMcpKeyDialog
        server={localKeyServer}
        onClose={() => setLocalKeyServer(null)}
        onConfigured={() => void refreshLocalState()}
      />

      <ConfirmDeleteDialog
        open={deleteSkillTarget !== null}
        onOpenChange={(next) => !next && setDeleteSkillTarget(null)}
        title={deleteSkillTarget ? `Delete "${deleteSkillTarget.name}"?` : "Delete skill?"}
        what="This removes the Team skill from this Space for everyone. Copies already applied to local computers stay until removed."
        confirmLabel="Delete"
        onConfirm={async () => {
          if (!deleteSkillTarget) return;
          await useTeamEnvStore.getState().deleteSkill(spaceId, deleteSkillTarget.id);
          notify({ message: `Deleted Team skill "${deleteSkillTarget.name}".` });
          setDeleteSkillTarget(null);
        }}
      />

      <ConfirmDeleteDialog
        open={deleteMcpTarget !== null}
        onOpenChange={(next) => !next && setDeleteMcpTarget(null)}
        title={deleteMcpTarget ? `Delete "${deleteMcpTarget.name}"?` : "Delete MCP server?"}
        what="This removes the Team MCP server definition from this Space. Members' local keys and staged configs remain on their computers."
        confirmLabel="Delete"
        onConfirm={async () => {
          if (!deleteMcpTarget) return;
          await useTeamEnvStore.getState().deleteMcpServer(spaceId, deleteMcpTarget.id);
          notify({ message: `Deleted Team MCP server "${deleteMcpTarget.name}".` });
          setDeleteMcpTarget(null);
        }}
      />
    </RowGroupStack>
  );
}
