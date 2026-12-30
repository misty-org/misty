import { useEffect } from "react";
import { BookOpen, Lightbulb } from "lucide-react";
import {
  Button,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Surface,
  Text,
  WorkbenchSetupGuide,
  notify,
  type WorkbenchStep,
} from "@misty/ui";
import { create } from "zustand";
import {
  activeLayoutView,
  desktopPageFromRoute,
  useSpaceWindowStore,
  useWorkspaceStore,
  type WorkspaceView,
} from "@/features/app-windows";
import { openSettings, useSettingsStore } from "@/features/settings";
import { openHubSection } from "@/shared/lib/hub_route";
import {
  spaceTasksPath,
  useTeamListResource,
  useProjectRepositoryStore,
  useWindowSpace,
  type Space,
} from "@/features/spaces";
import { createDeviceSetting } from "@/shared/lib/device_setting";
import { useMessageNotices } from "@/shared/lib/message_notices";
import {
  globalPagePath,
  useNavigationOwner,
} from "@/desktop/shell/DesktopLayout/navbar/shell_modes";
import { openSidebarRoute } from "@/desktop/shell/DesktopLayout/navbar/space_navigation";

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

const useFirstRunGuideStore = create<{ open: boolean; setOpen(open: boolean): void }>((set) => ({
  open: false,
  setOpen: (open) => set({ open }),
}));

export function openFirstRunGuidesDialog() {
  useFirstRunGuideStore.getState().setOpen(true);
}

/** Re-opens the first-run checklist across all scopes and launches the quick-start guides dialog. */
export function replayFirstRunHelp() {
  setupStore()
    .getState()
    .set((current) =>
      Object.fromEntries(
        Object.entries(current).map(([k, v]) => [k, { ...v, checklistHidden: false }]),
      ),
    );
  openFirstRunGuidesDialog();
  notify({ message: "First-run help and checklist re-enabled." });
}

export function FirstRunGuidesDialog() {
  const open = useFirstRunGuideStore((s) => s.open);
  const setOpen = useFirstRunGuideStore((s) => s.setOpen);
  if (!open) return null;
  const guides = [
    {
      title: "1. Start your first task",
      body: "Pick a local folder in Build, type @ to reference files or / for slash commands, and press Enter. Open companion panes (+ Changes, Files, Terminal, Browser, Tasks, Simulator) anytime.",
    },
    {
      title: "2. Isolated Git worktrees",
      body: "Run parallel threads on separate branches without touching your main checkout. Misty stores worktrees under .worktrees/<branch> and supports per-repo setup scripts.",
    },
    {
      title: "3. Bots & schedules",
      body: "Create a Bot for ongoing work, customize its mascot, give it schedules or app-event triggers, and optionally enable its own isolated Linux computer.",
    },
    {
      title: "4. Multi-computer & phone",
      body: "Pair additional computers or your phone in Hub → Devices. Credentials and sign-ins always stay on each computer.",
    },
  ];
  return (
    <Dialog open={open} onOpenChange={(next) => !next && setOpen(false)}>
      <DialogContent size="lg" layout="scroll">
        <DialogHeader>
          <div className="flex items-center gap-2">
            <BookOpen className="text-tone-blue" aria-hidden="true" />
            <DialogTitle>First-run help &amp; quick guides</DialogTitle>
          </div>
        </DialogHeader>
        <DialogBody className="flex flex-col gap-3">
          <div className="grid grid-cols-1 gap-2.5 sm:grid-cols-2">
            {guides.map((g) => (
              <Surface key={g.title} tone="faint" radius="md" className="flex flex-col gap-1 p-3">
                <Text size="meta" weight="medium">
                  {g.title}
                </Text>
                <Text size="caption" tone="muted" wrap>
                  {g.body}
                </Text>
              </Surface>
            ))}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="primary" onClick={() => setOpen(false)}>
            Got it
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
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
  const projects = useTeamListResource(spaceId ?? "");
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
      action: "Open",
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
      action: "Open",
      onSelect: () => openHubSection("engines-clis"),
    },
    {
      id: "agent-capabilities",
      name: "Review agent skills",
      done: !!progress.skills,
      description: "See which skills your local CLIs can use.",
      action: "Open",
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
            project ? { team: project.id, surface: "settings" } : { newTeam: "1" },
          ),
        ),
      );
    steps.push(
      {
        id: "task-sources",
        name: "Connect a repository",
        done: available.some((p) => !!p.repository_url),
        description: "Connect a team to its repository for issues and pull requests.",
        action: "Open",
        onSelect: settings,
      },
      {
        id: "add-two-repos",
        name: "Start work in multiple repos",
        done: new Set(linked.map((p) => paths[p.id])).size >= 2,
        description: "Link local checkouts for two teams to switch between repositories.",
        action: "Open",
        onSelect: () => visit(spaceTasksPath(spaceId)),
      },
      {
        id: "two-worktrees",
        name: "Work on two tasks at once",
        done: worktreeCount > linked.length,
        description:
          "Choose New worktree in a linked team’s sidebar menu for an isolated checkout.",
        action: "Open",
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
      {!progress.checklistHidden ? (
        <div className="mt-1 flex items-center justify-between gap-2 px-3 py-1">
          <div className="flex min-w-0 items-center gap-1">
            <Lightbulb className="text-tone-blue" aria-hidden="true" />
            <Text size="micro" tone="muted" wrap>
              Hint: Type @ for files, / for commands, or click + for panes.
            </Text>
          </div>
          <Button size="sm" variant="quiet" onClick={openFirstRunGuidesDialog}>
            Guides
          </Button>
        </div>
      ) : null}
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
  if (
    !loaded ||
    !account ||
    (spaceId && space?.id !== spaceId) ||
    typeof useWorkspaceStore !== "function" ||
    typeof useTeamListResource !== "function" ||
    typeof useProjectRepositoryStore !== "function"
  ) {
    return null;
  }
  const context = { owner, spaceId, space, progress: progress ?? {} };
  return <Checklist key={owner} {...props} {...context} />;
}
