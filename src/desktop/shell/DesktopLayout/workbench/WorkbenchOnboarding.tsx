// Adapted from Orca's setup-guide and bots/sidebar-bots-card-pitch.
// Copyright (c) 2026 Lovecast Inc. MIT, see NOTICE.
import { useEffect } from "react";
import { WorkbenchSetupGuide, type WorkbenchStep } from "@misty/ui";
import {
  activeLayoutView,
  desktopPageFromRoute,
  useSpaceWindowStore,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { openSettings, useSettingsStore } from "@/features/settings";
import {
  spaceTasksPath,
  useProjectListResource,
  useProjectRepositoryStore,
  useWindowSpace,
  type Space,
} from "@/features/spaces";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { useMessageNotices } from "@/shared/lib/message_notices";
import { globalPagePath, useNavigationOwner } from "@/desktop/shell/DesktopLayout/shell_modes";
import { openSidebarRoute } from "@/desktop/shell/DesktopLayout/space_navigation";

type Progress = {
  checklistHidden?: boolean;
  notifications?: boolean;
  skills?: boolean;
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
type Props = {
  worktreeCount?: number;
  onOpen(view: WorkspaceView): void;
};
type Context = { owner: string; spaceId: string | null; space?: Space; progress: Progress };

function Checklist({ owner, progress, spaceId, worktreeCount = 0, onOpen }: Context & Props) {
  const projects = useProjectListResource(spaceId ?? "");
  const repoStore = useProjectRepositoryStore();
  const paths = repoStore.byProjectId;
  const available = (projects.data ?? []).filter((p) => p.space_id === spaceId && !p.archived_at);
  const linked = available.filter((p) => paths[p.id]);
  const notifications = useMessageNotices((s) => s.value.spaces !== "off");
  const engine = useSettingsStore(
    (s) => (s.settings?.document.agent as { default_engine?: string } | undefined)?.default_engine,
  );
  const page = useWorkspaceStore((s) =>
    desktopPageFromRoute(activeLayoutView(s.layout)?.route ?? ""),
  );
  useEffect(() => {
    if (page === "skills" && !progress.skills) record(owner, { skills: true });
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
      onSelect: () => visit(globalPagePath("skills")),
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
  return (
    <>
      <WorkbenchSetupGuide
        ready={!spaceId || !!projects.data || !!projects.error}
        steps={steps}
        dismissed={!!progress.checklistHidden}
        onHide={() => record(owner, { checklistHidden: true })}
      />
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
  return <Checklist key={owner} {...props} {...context} />;
}
