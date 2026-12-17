// Adapted from Orca's setup-guide and bots/sidebar-bots-card-pitch.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { useEffect, useRef, useState } from "react";
import { WorkbenchFirstBot, WorkbenchSetupGuide, type WorkbenchStep } from "@misty/ui";
import {
  isAPISessionTransitioning,
  isAPISignedOut,
  readAPIAccountId,
  readAPISessionGeneration,
} from "@/api/client/session";
import {
  NewAgentDialogOpen,
  ProjectSessionImport,
  usePersonalAgentsStore,
} from "@/features/agents";
import {
  activeLayoutView,
  currentProfile,
  currentWindowId,
  desktopPageFromRoute,
  spaceWindow,
  useSpaceWindowStore,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { openSettings, useSettingsStore } from "@/features/settings";
import {
  spaceTasksPath,
  useProjectListResource,
  useProjectRepositoryStore,
  useSpaceConversationList,
  useSpacesStore,
  useWindowSpace,
  type Space,
} from "@/features/spaces";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { projectRemote } from "@/shared/lib/project_remote";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { localPagePath, useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import { openSidebarRoute } from "@/desktop/shell/DesktopLayout/space_navigation";

type Progress = {
  checklistHidden?: boolean;
  botHidden?: boolean;
  botSeen?: boolean;
  notifications?: boolean;
  skills?: boolean;
  terminal?: boolean;
  automations?: boolean;
  sessions?: boolean;
};
function createSetupStore() {
  return createDeviceSetting<Record<string, Progress>>({
    scope: "shell.workbench-onboarding.v1",
    defaults: {},
    normalize: (raw) => {
      if (!raw || typeof raw !== "object" || Array.isArray(raw)) return {};
      return Object.fromEntries(
        Object.entries(raw)
          .filter(([, v]) => !!v && typeof v === "object")
          .slice(-200),
      );
    },
  });
}
let setup: ReturnType<typeof createSetupStore> | undefined;
const setupStore = () => (setup ??= createSetupStore());
function record(key: string, patch: Progress) {
  setupStore()
    .getState()
    .set((current) =>
      Object.fromEntries(
        [
          ...Object.entries(current).filter(([id]) => id !== key),
          [key, { ...current[key], ...patch }],
        ].slice(-200),
      ),
    );
}
// Keep showing the full card for the launch that first displayed it.
const pitchedThisLaunch = new Set<string>();
type Props = {
  slot: "bots" | "checklist";
  worktreeCount?: number;
  onOpen(view: WorkspaceView): void;
};
type Context = { owner: string; spaceId: string | null; space?: Space; progress: Progress };

function FirstBot({ owner, progress, spaceId }: Context) {
  const [open, setOpen] = useState(false);
  const { account } = useNavigationOwner();
  const loaded = usePersonalAgentsStore((s) => s.accountId === account && !s.loading && !s.error);
  const conversations = useSpaceConversationList(spaceId ?? "");
  // The parent checks for visible local agents and active sessions. A failed or
  // outstanding catalog read must not tell the user they have no bots.
  const knownEmpty =
    loaded &&
    (!spaceId ||
      (!!conversations.data &&
        !conversations.error &&
        !conversations.data.some(
          (row) =>
            row.space_id === spaceId && row.kind === "agent" && !!row.agent_id && !row.archived_at,
        )));
  const pitch =
    knownEmpty && !progress.botHidden && (!progress.botSeen || pitchedThisLaunch.has(owner));
  useEffect(() => {
    if (!pitch || progress.botSeen) return;
    pitchedThisLaunch.add(owner);
    record(owner, { botSeen: true });
  }, [owner, pitch, progress.botSeen]);
  if (!open && (!knownEmpty || progress.botHidden)) return null;
  return (
    <>
      <WorkbenchFirstBot
        pitch={pitch}
        onNewBot={() => setOpen(true)}
        onSkip={hasTauriInternals() ? () => record(owner, { botHidden: true }) : undefined}
      />
      <NewAgentDialogOpen open={open} onOpenChange={setOpen} spaceId={spaceId ?? ""} />
    </>
  );
}

function Checklist({ owner, progress, spaceId, space, worktreeCount = 0, onOpen }: Context & Props) {
  const { account, profile, windowId } = useNavigationOwner();
  const projects = useProjectListResource(spaceId ?? "");
  const repoStore = useProjectRepositoryStore();
  const paths = repoStore.byProjectId;
  const available = (projects.data ?? []).filter((p) => p.space_id === spaceId && !p.archived_at);
  const liveAvailable = useRef(available);
  liveAvailable.current = available;
  const linked = available.filter((p) => paths[p.id]);
  const [importTarget, setImportTarget] = useState<{
    projectId: string;
    title: string;
    folder: string;
    remoteKey: string;
    current(): boolean;
  }>();
  const notifications = useMessageNotices((s) => s.value.spaces !== "off");
  const engine = useSettingsStore(
    (s) => (s.settings?.document.agent as { default_engine?: string } | undefined)?.default_engine,
  );
  const page = useWorkspaceStore((s) =>
    desktopPageFromRoute(activeLayoutView(s.layout)?.route ?? ""),
  );
  useEffect(() => {
    if (page !== "skills" && page !== "terminal" && page !== "automations") return;
    if (!progress[page]) record(owner, { [page]: true });
  }, [page, owner, progress]);
  const visit = (route: string) => openSidebarRoute(route, onOpen);
  const steps: WorkbenchStep[] = [
    {
      id: "notifications",
      name: "Turn on notifications",
      done: notifications && !!progress.notifications,
      description: "Choose which updates should reach you while an agent works.",
      action: "Review notifications",
      onSelect: () => {
        openSettings("notifications");
        record(owner, { notifications: true });
      },
    },
    {
      id: "default-agent",
      name: "Choose your default agent",
      done: !!engine,
      description: "Pick a local CLI for new agent sessions.",
      action: "Open CLI settings",
      onSelect: () => openSettings("engines-clis"),
    },
    {
      id: "agent-capabilities",
      name: "Review agent skills",
      done: !!progress.skills,
      description: "See which skills your local CLIs can use.",
      action: "Open Skills",
      onSelect: () => visit(localPagePath(spaceId, "skills")),
    },
  ];
  if (spaceId) {
    const project = available.find((p) => p.can_manage);
    const settings = () =>
      visit(
        spaceTasksPath(
          spaceId,
          new URLSearchParams(
            project ? { project: project.id, surface: "settings" } : { newProject: "1" },
          ),
        ),
      );
    steps.push(
      {
        id: "task-sources",
        name: "Connect a repository",
        done: available.some((p) => !!p.repository_url),
        description: "Connect a project to its repository for issues and pull requests.",
        action: "Open Projects",
        onSelect: settings,
      },
      {
        id: "setup-script",
        name: "Explore automations",
        done: !!progress.automations,
        description: "Schedule a prompt or review a workflow on your own computer.",
        action: "Open Automations",
        onSelect: () => visit(localPagePath(spaceId, "automations")),
      },
      {
        id: "add-two-repos",
        name: "Start work in multiple repos",
        done: new Set(linked.map((p) => paths[p.id])).size >= 2,
        description: "Link local checkouts for two projects to switch between repositories.",
        action: "Open Projects",
        onSelect: () => visit(spaceTasksPath(spaceId)),
      },
      {
        id: "two-worktrees",
        name: "Work on two tasks at once",
        done: worktreeCount > linked.length,
        description:
          "Choose New worktree in a linked project’s sidebar menu for an isolated checkout.",
        action: "Open Projects",
        onSelect: () => visit(spaceTasksPath(spaceId)),
      },
    );
  }
  const personalSessions =
    hasTauriInternals() &&
    !!spaceId &&
    !!account &&
    !!space?.is_personal &&
    space.owner_user_id === account &&
    repoStore.owns(account, spaceId, profile)
      ? linked
          .filter(
            (p) => p.owner_user_id === account && !!projectRemote(p.repository_url ?? ""),
          )
          .map((p) => ({
            project: p,
            folder: paths[p.id]!,
            remote: projectRemote(p.repository_url ?? "")!,
          }))
      : [];
  if (personalSessions.length > 0 && spaceId && account) {
    steps.push({
      id: "import-sessions",
      name: "Import CLI sessions",
      done: !!progress.sessions,
      description: "Review local Claude Code or Codex history and continue in a private thread.",
      action: personalSessions.length === 1 ? "Import sessions" : "Open Projects",
      onSelect: () => {
        if (personalSessions.length > 1) {
          visit(spaceTasksPath(spaceId));
          return;
        }
        const entry = personalSessions[0]!;
        const session = readAPISessionGeneration();
        const generation = repoStore.generation;
        setImportTarget({
          projectId: entry.project.id,
          title: entry.project.name,
          folder: entry.folder,
          remoteKey: entry.remote.key,
          current: () => {
            const spaces = useSpacesStore.getState();
            const source = spaces.spaces.find((item) => item.id === spaceId);
            const found = liveAvailable.current.filter((item) => item.id === entry.project.id);
            const repos = useProjectRepositoryStore.getState();
            return (
              !!source &&
              spaces.snapshotReady &&
              !spaces.referenceOnly &&
              source.is_personal === true &&
              source.owner_user_id === account &&
              session === readAPISessionGeneration() &&
              readAPIAccountId() === account &&
              !isAPISignedOut() &&
              !isAPISessionTransitioning() &&
              currentProfile().id === profile &&
              currentWindowId() === windowId &&
              spaceWindow().spaceId === spaceId &&
              found.length === 1 &&
              found[0]!.space_id === spaceId &&
              !found[0]!.archived_at &&
              found[0]!.revision === entry.project.revision &&
              found[0]!.repository_url === entry.project.repository_url &&
              found[0]!.owner_user_id === entry.project.owner_user_id &&
              repos.generation === generation &&
              repos.owns(account, spaceId, profile) &&
              repos.byProjectId[entry.project.id] === entry.folder
            );
          },
        });
      },
    });
  }
  steps.push({
    id: "terminal",
    name: "Explore Terminal",
    done: !!progress.terminal,
    description: "Switch to Terminal to work with local command-line tools.",
    action: "Open Terminal",
    onSelect: () => {
      visit(localPagePath(spaceId, "terminal"));
      record(owner, { terminal: true });
    },
  });
  return (
    <>
      <WorkbenchSetupGuide
        ready={!spaceId || !!projects.data || !!projects.error}
        steps={steps}
        dismissed={!!progress.checklistHidden}
        onHide={() => record(owner, { checklistHidden: true })}
      />
      {importTarget && spaceId && account && (
        <ProjectSessionImport
          access={{
            checkout: {
              account,
              profile,
              windowId,
              spaceId,
              folder: importTarget.folder,
              remoteKey: importTarget.remoteKey,
            },
            name: importTarget.title,
            project: importTarget.projectId,
            current: importTarget.current,
          }}
          onOpenRoute={(route) => {
            record(owner, { sessions: true });
            requestOpenRoute(route, true);
          }}
          close={() => setImportTarget(undefined)}
        />
      )}
    </>
  );
}

export function WorkbenchOnboarding(props: Props) {
  const { account, profile } = useNavigationOwner();
  const spaceId = useSpaceWindowStore((s) => s.identity.spaceId);
  const space = useWindowSpace();
  const owner = JSON.stringify([account, profile, spaceId]);
  const useSetup = setupStore();
  const loaded = useSetup((s) => s.loaded);
  const progress = useSetup((s) => s.value[owner]);
  if (!loaded || !account || (spaceId && space?.id !== spaceId)) return null;
  const context = { owner, spaceId, space, progress: progress ?? {} };
  return props.slot === "bots" ? (
    <FirstBot key={owner} {...context} />
  ) : (
    <Checklist key={owner} {...props} {...context} />
  );
}
