import { useMemo } from "react";
import { History, Layers } from "lucide-react";
import { MigrationDialog, Surface, Text, type MigrationSourceItem } from "@misty/ui";
import { closeMigrationModal, openMigrationModal } from "@/features/migrations";
import { cliSessionKey } from "@/native/session_import";
import { EarlierImports, ImportSetupConfirm, ImportSetupList, ImportSetupResults } from "./list/ImportSetup";
import { normalizeRepositoryPath } from "./repository_registry";
import { AgentProjectsImportPanel } from "./AgentProjectsImportPanel";
import { SessionImportConfirmStep } from "./SessionImportConfirmStep";
import { SessionImportResultStep } from "./SessionImportResultStep";
import { SessionImportSelectStep, type ImportView } from "./SessionImportSelectStep";
import { useAgentMigration, type AgentMigrationSource } from "./use_agent_migration";

export function openSessionImportDialog(source?: AgentMigrationSource): void {
  openMigrationModal("agents", source ?? null);
}

export function closeSessionImportDialog(): void {
  closeMigrationModal();
}

export function SessionImportDialog() {
  const m = useAgentMigration();

  const sources: MigrationSourceItem[] = useMemo(
    () => [
      {
        id: "projects",
        title: "Local projects",
        subtitle: "Cursor, VS Code, Windsurf, Zed, JetBrains, Claude Code, Codex, OpenCode, Gemini CLI",
        mark: "cursor",
        badge: m.unlinkedProjectCount > 0 ? `${m.unlinkedProjectCount} found` : undefined,
      },
      {
        id: "sessions",
        title: "Agent sessions & transcripts",
        subtitle: "Resumable Claude Code & Codex chats, plus Gemini CLI, OpenCode, Cursor, and Cline",
        mark: "claude-color",
        badge:
          m.sessions.filter((s) => !s.alreadyImported).length > 0
            ? `${m.sessions.filter((s) => !s.alreadyImported).length} found`
            : undefined,
      },
      {
        id: "setup",
        title: "Skills, instructions & MCP servers",
        subtitle: "Import reusable skills, rules, and MCP definitions without API keys or secrets",
        icon: <Layers aria-hidden="true" />,
        badge: m.setupState.setup?.items.filter((i) => i.status === "ready").length
          ? `${m.setupState.setup.items.filter((i) => i.status === "ready").length} ready`
          : undefined,
      },
      {
        id: "earlier",
        title: "Earlier imports",
        subtitle: "Review or undo previous agent, project, and setup imports atomically",
        icon: <History aria-hidden="true" />,
        badge: m.imports.length > 0 ? `${m.imports.length}` : undefined,
      },
    ],
    [m.imports.length, m.sessions, m.setupState.setup?.items, m.unlinkedProjectCount],
  );

  const handleSelectSource = (next: string | null) => {
    m.setSource(next as AgentMigrationSource | null);
    m.setSessionPhase("select");
  };

  const confirmLabel =
    m.source === "projects"
      ? `Add ${m.selectedProjectPaths.size || ""} project${m.selectedProjectPaths.size === 1 ? "" : "s"}`.trim()
      : m.source === "sessions"
        ? m.sessionPhase === "confirm"
          ? "Import"
          : "Continue"
        : m.source === "setup"
          ? "Import"
          : undefined;

  const confirmDisabled =
    m.source === "projects"
      ? m.selectedProjectPaths.size === 0
      : m.source === "sessions"
        ? m.selectedSessions.length === 0
        : m.source === "setup"
          ? m.setupState.selectedSetup.length === 0
          : true;

  const hideConfirm =
    m.source === "earlier" || m.sessionPhase === "importing" || m.sessionPhase === "complete";

  const onConfirm =
    m.source === "projects"
      ? () => void m.handleImportProjects()
      : m.source === "sessions"
        ? m.sessionPhase === "confirm"
          ? () => void m.handleImportSessionsOrSetup()
          : () => m.setSessionPhase("confirm")
        : m.source === "setup"
          ? () => void m.handleImportSessionsOrSetup()
          : undefined;

  const canUndoSessions =
    m.sessionPhase === "complete" &&
    Boolean(m.importId) &&
    (m.importResults.some((r) => r.ok && !r.alreadyExisted) || m.setupResults.some((r) => r.ok));

  const onUndo =
    m.source === "projects" && m.lastProjectsImportId
      ? () => void m.undo(m.lastProjectsImportId!)
      : canUndoSessions && m.importId
        ? () => void m.undo(m.importId!)
        : undefined;

  return (
    <MigrationDialog
      open={m.open}
      onOpenChange={(next) => {
        if (!next) closeMigrationModal();
      }}
      size="lg"
      title="Import projects & agents"
      description="Read-only import from local editors and agent tools. Keys and secrets are never copied."
      contextBadge="Personal"
      sources={sources}
      selectedSourceId={m.source}
      onSelectSource={handleSelectSource}
      busy={m.importingProjects || m.sessionPhase === "importing" || m.undoing !== null}
      confirmLabel={confirmLabel}
      confirmDisabled={confirmDisabled}
      hideConfirm={hideConfirm}
      onConfirm={onConfirm}
      onUndo={onUndo}
    >
      {m.source === "projects" ? (
        <AgentProjectsImportPanel
          projects={m.projects}
          existingPaths={m.repoPathsInBuild}
          selectedPaths={m.selectedProjectPaths}
          query={m.projectQuery}
          onQueryChange={m.setProjectQuery}
          loading={m.projectsLoading}
          error={m.projectsError}
          warnings={m.projectsWarnings}
          onToggle={(path) =>
            m.setSelectedProjectPaths((prev) => {
              const next = new Set(prev);
              if (next.has(path)) next.delete(path);
              else next.add(path);
              return next;
            })
          }
          onToggleAll={(checked) => {
            const available = m.projects
              .filter((p) => !m.repoPathsInBuild.has(normalizeRepositoryPath(p.path)))
              .map((p) => p.path);
            m.setSelectedProjectPaths(checked ? new Set(available) : new Set());
          }}
          onRefresh={() => void m.runDiscoverProjects()}
          onScanFolder={() => void m.handleScanFolder()}
        />
      ) : m.source === "sessions" ? (
        m.sessionPhase === "select" ? (
          <SessionImportSelectStep
            embedded
            view={"chats" as ImportView}
            onViewChange={() => {}}
            setupCount={0}
            setup={null}
            earlier={null}
            engineFilter={m.engineFilter}
            onEngineFilterChange={m.setEngineFilter}
            showImported={m.showImported}
            onShowImportedChange={m.setShowImported}
            query={m.query}
            onQueryChange={m.setQuery}
            visibleImportableCount={m.visibleImportable.length}
            allVisibleSelected={m.allVisibleSelected}
            onToggleAllVisible={(checked) => {
              m.setSelectedKeys((prev) => {
                const next = new Set(prev);
                for (const s of m.visibleImportable) {
                  if (checked) next.add(cliSessionKey(s));
                  else next.delete(cliSessionKey(s));
                }
                return next;
              });
            }}
            selectedCount={m.selectedSessions.length}
            totalSessions={m.sessions.length}
            warnings={m.warnings}
            loading={m.loadingSessions}
            discoverError={m.discoverError}
            onRefresh={() => void m.runDiscoverSessions()}
            groups={m.groups}
            selectedKeys={m.selectedKeys}
            onToggleFolderGroup={(folderSessions, checked) => {
              m.setSelectedKeys((prev) => {
                const next = new Set(prev);
                for (const s of folderSessions) {
                  if (s.alreadyImported) continue;
                  if (checked) next.add(cliSessionKey(s));
                  else next.delete(cliSessionKey(s));
                }
                return next;
              });
            }}
            onToggleSession={(session) => {
              if (session.alreadyImported) return;
              const k = cliSessionKey(session);
              m.setSelectedKeys((prev) => {
                const next = new Set(prev);
                if (next.has(k)) next.delete(k);
                else next.add(k);
                return next;
              });
            }}
            onOpenExisting={m.openThread}
            onCancel={closeMigrationModal}
            onContinue={() => m.setSessionPhase("confirm")}
          />
        ) : m.sessionPhase === "confirm" ? (
          <SessionImportConfirmStep
            embedded
            selectedGroups={m.selectedGroups}
            selectedCount={m.selectedSessions.length}
            repoPathsInBuild={m.repoPathsInBuild}
            linkedFolders={m.linkedFolders}
            grantingFolder={m.grantingFolder}
            folderOverrides={m.folderOverrides}
            remapOptions={m.remapOptions}
            onGrantFolder={(folderPath) => void m.handleGrantFolder(folderPath)}
            onOverrideFolder={(groupKey, target) =>
              m.setFolderOverrides((prev) => ({ ...prev, [groupKey]: target }))
            }
            setupCount={0}
            setup={null}
            onBack={() => m.setSessionPhase("select")}
            onImport={() => void m.handleImportSessionsOrSetup()}
          />
        ) : (
          <SessionImportResultStep
            embedded
            importing={m.sessionPhase === "importing"}
            doneCount={m.importProgress.done}
            totalCount={m.importProgress.total}
            results={m.importResults}
            setupCount={0}
            setup={null}
            undoing={m.undoing !== null}
            onUndo={onUndo}
            onOpenThread={m.openThread}
            onClose={closeMigrationModal}
          />
        )
      ) : m.source === "setup" ? (
        m.sessionPhase === "complete" || m.sessionPhase === "importing" ? (
          <SessionImportResultStep
            embedded
            importing={m.sessionPhase === "importing"}
            doneCount={m.importProgress.done}
            totalCount={m.importProgress.total}
            results={[]}
            setupCount={m.setupResults.filter((r) => r.ok).length}
            setup={<ImportSetupResults results={m.setupResults} />}
            undoing={m.undoing !== null}
            onUndo={onUndo}
            onOpenThread={m.openThread}
            onClose={closeMigrationModal}
          />
        ) : (
          <div className="grid gap-3">
            <ImportSetupList
              preview={m.setupState.setup}
              loading={m.setupState.setupLoading}
              error={m.setupState.setupError}
              selected={m.setupState.setupKeys}
              onToggle={m.setupState.toggleSetup}
              onTarget={m.setupState.setSetupTarget}
              onRetry={m.setupState.lookAgain}
            />
            {m.setupState.selectedSetup.length > 0 ? (
              <ImportSetupConfirm
                items={m.setupState.selectedSetup}
                targetName={m.setupState.setupTargetName}
              />
            ) : null}
          </div>
        )
      ) : (
        <Surface tone="faint" radius="md" className="p-3">
          {m.imports.length === 0 ? (
            <Text size="meta" tone="muted">
              No imports recorded yet.
            </Text>
          ) : (
            <EarlierImports imports={m.imports} undoing={m.undoing} onUndo={(id) => void m.undo(id)} />
          )}
        </Surface>
      )}
    </MigrationDialog>
  );
}
