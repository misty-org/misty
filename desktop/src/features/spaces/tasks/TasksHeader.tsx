import type { ReactNode } from "react";
import { Layers, MoreHorizontal, Star } from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  FramedBar,
  IconButton,
  MenuTrigger,
  PathLine,
  type PathLineSegment,
} from "@misty-ui/desktop";
import { WORKFLOW_SKILL_MAP } from "@misty/agent-kit/composer/workflowSkills";
import { cycleDays, cycleName } from "@misty/core/tasks/cycles";
import type { FavoriteKind } from "@misty/core/tasks/projectTypes";
import { useReviewDraftController } from "@features/spaces/code-review/ReviewDraftButtons";
import { placeNames } from "./TasksSidebar";
import { teamPlaceNames } from "./TasksSidebarTeams";
import { CycleIcon, ProjectMark, TeamMark, ViewMark } from "./ToneIcon";
import { inTeam, type OwnPlace, type SpacePlace } from "./taskScope";
import type { TasksPageState } from "./useTasksPageState";

/** Where the page is, from the team down. Each step leads there, and the last one switches. */
export function trailOf(s: TasksPageState): PathLineSegment[] {
  const { scope, team, list, work } = s;
  const teamStep: PathLineSegment[] = team
    ? [
        {
          id: "team",
          icon: <TeamMark setups={s.data.setups} teamId={team.id} />,
          label: team.name,
          onSelect: () => s.go({ kind: "team_home", id: team.id }),
        },
      ]
    : [];
  switch (scope.kind) {
    case "cycle": {
      const { cycle } = list;
      const beside = work.cycles.filter((item) => item.team_id === cycle?.team_id);
      return [
        ...teamStep,
        ...(team
          ? [
              {
                id: "cycles",
                label: "Cycles",
                onSelect: () => s.go({ kind: "cycles", id: team.id }),
              },
            ]
          : []),
        {
          id: "cycle",
          icon: CycleIcon,
          label: cycle ? cycleName(cycle) : "Cycle",
          picker: {
            label: "Go to cycle",
            value: scope.id,
            options: [...beside]
              .sort((a, b) => b.number - a.number)
              .map((item) => ({
                value: item.id,
                label: cycleName(item),
                detail: cycleDays(item),
              })),
            searchLabel: "Go to cycle…",
            emptyLabel: "No cycles match",
            onPick: (id) => s.go({ kind: "cycle", id }),
          },
        },
      ];
    }
    case "project":
      return [
        { id: "projects", label: "Projects", onSelect: () => s.go({ kind: "projects" }) },
        {
          id: "project",
          icon: <ProjectMark project={list.project} />,
          label: list.project?.name ?? "Project",
          picker: {
            label: "Go to project",
            value: scope.id,
            options: work.projects.map((item) => ({
              value: item.id,
              label: item.name,
              icon: <ProjectMark project={item} />,
            })),
            searchLabel: "Go to project…",
            emptyLabel: "No projects match",
            onPick: (id) => s.go({ kind: "project", id }),
          },
        },
      ];
    case "view": {
      const { view } = list;
      const teamId = view?.team_id;
      return [
        ...teamStep,
        {
          id: "views",
          label: "Views",
          onSelect: () => s.go(teamId ? { kind: "team_views", id: teamId } : { kind: "views" }),
        },
        { id: "view", icon: view && <ViewMark view={view} />, label: view?.name ?? "View" },
      ];
    }
    default:
      return inTeam(scope)
        ? [...teamStep, { id: "place", label: teamPlaceNames[scope.kind] ?? "Team" }]
        : [{ id: "place", label: placeNames[scope.kind as OwnPlace | SpacePlace] }];
  }
}

/** What the page is about, where that can be starred. */
function starOf(s: TasksPageState): { kind: FavoriteKind; id: string } | undefined {
  const { scope } = s;
  if (scope.kind === "project" || scope.kind === "view" || scope.kind === "cycle")
    return { kind: scope.kind, id: scope.id };
  return scope.kind === "team_home" ? { kind: "team", id: scope.id } : undefined;
}

/** Where the page is, what can be done with it, and the one thing people come here to do. */
export function TasksHeader({
  s,
  lead,
  menu,
  children,
}: {
  s: TasksPageState;
  /** What stands before the page's place, such as the Space it is in while the sidebar is away. */
  lead?: ReactNode;
  menu?: ReactNode;
  children?: ReactNode;
}) {
  const star = starOf(s);
  const starred = star ? s.work.isFavorite(star.kind, star.id) : false;
  const trail = trailOf(s);
  const batchDraft = useReviewDraftController({ spaceId: s.space.id });
  const visibleTasks = s.openTasks;
  const runBatchTickets = () => {
    const keys = visibleTasks
      .slice(0, 30)
      .map((t) => `${t.key}: ${t.title}`)
      .join("\n");
    const prompt = WORKFLOW_SKILL_MAP["batch-tickets"]!.buildPrompt(
      keys ? `Tasks to batch:\n${keys}` : (trail[trail.length - 1]?.label ?? "current tasks"),
      { spaceId: s.space.id },
    );
    batchDraft.start({
      mode: "send",
      title: "Run tickets in dependency batches",
      prompt,
    });
  };
  return (
    <>
      <FramedBar
        start={
          <div className="flex min-w-0 items-center gap-0.5">
            {lead}
            <PathLine
              label="Where you are"
              segments={trail}
              className={lead ? "pl-1" : undefined}
            />
            {star ? (
              <IconButton
                label={starred ? "Remove from favorites" : "Add to favorites"}
                aria-pressed={starred}
                onClick={() => s.work.toggleFavorite(star.kind, star.id)}
              >
                <Star fill={starred ? "currentColor" : "none"} />
              </IconButton>
            ) : null}
            {menu ? (
              <DropdownMenu>
                <MenuTrigger iconOnly icon={MoreHorizontal} label="More" />
                <DropdownMenuContent align="start">{menu}</DropdownMenuContent>
              </DropdownMenu>
            ) : null}
          </div>
        }
      >
        {batchDraft.canDraft && visibleTasks.length > 0 ? (
          <Button variant="quiet" size="sm" icon={Layers} onClick={runBatchTickets}>
            Run in batches
          </Button>
        ) : null}
        {children}
      </FramedBar>
      {batchDraft.dialog}
    </>
  );
}
