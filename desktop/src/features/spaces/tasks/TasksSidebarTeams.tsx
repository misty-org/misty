import {
  Archive,
  Eye,
  House,
  Inbox,
  Layers,
  ListTodo,
  LogIn,
  LogOut,
  Plus,
  RefreshCw,
  Settings2,
  FolderGit2,
  Box,
  Star,
  StarOff,
  type LucideIcon,
} from "lucide-react";
import {
  IconButton,
  MenuItem,
  MenuSeparator,
  NavBranch,
  usePointerReorder,
} from "@misty-ui/desktop";
import type { SpaceTeam } from "@misty/work/tasks/taskTypes";
import { projectRepositoryPort } from "@/features/spaces/code-review/projectPorts";
import { useProjectCheckout } from "@/features/spaces/code-review/projectRepositoryStore";
import { failed } from "./taskErrors";
import { sameScope, type TaskScope, type TeamPlace } from "./taskScope";
import { sidebarParts } from "./tasksSidebarHelpers";
import { tasksAPI } from "./tasksApi";
import { PlaceRow, PlaceSection } from "./TasksSidebarRow";
import { TeamMark } from "./ToneIcon";
import { teamActions } from "./useTeamActions";
import type { TasksPageState } from "./useTasksPageState";

/** What stands under a team, in order. Some teams have no use for triage, cycles or a repository. */
const teamRows: readonly { kind: TeamPlace; label: string; Icon: LucideIcon }[] = [
  { kind: "team_home", label: "Home", Icon: House },
  { kind: "triage", label: "Triage", Icon: Inbox },
  { kind: "team", label: "Tasks", Icon: ListTodo },
  { kind: "cycles", label: "Cycles", Icon: RefreshCw },
  { kind: "team_projects", label: "Projects", Icon: Box },
  { kind: "team_views", label: "Views", Icon: Layers },
  { kind: "repository", label: "Repository", Icon: FolderGit2 },
];
export const teamPlaceNames = Object.fromEntries(
  teamRows.map(({ kind, label }) => [kind, label]),
) as Record<TeamPlace, string>;

/** The menu of a team, wherever the team is listed. */
export function TeamMenuItems({ s, team }: { s: TasksPageState; team: SpaceTeam }) {
  const { join, leave, archive } = teamActions(s);
  const starred = s.work.isFavorite("team", team.id);
  return (
    <>
      <MenuItem icon={Plus} label="New task" onSelect={() => s.startTask({ team_id: team.id })} />
      <MenuItem
        icon={starred ? StarOff : Star}
        label={starred ? "Remove from favorites" : "Add to favorites"}
        onSelect={() => s.work.toggleFavorite("team", team.id)}
      />
      <MenuItem
        icon={Settings2}
        label="Team settings"
        onSelect={() => s.go({ kind: "settings", id: team.id })}
      />
      <MenuSeparator />
      {team.role ? (
        <MenuItem icon={LogOut} label="Leave team" onSelect={() => leave(team)} />
      ) : (
        <MenuItem icon={LogIn} label="Join team" onSelect={() => join(team)} />
      )}
      {team.can_manage ? (
        <MenuItem icon={Archive} label="Archive team" onSelect={() => archive(team)} />
      ) : null}
    </>
  );
}

/** Whether a page belongs under a row of the sidebar, though the row leads elsewhere. */
function leadsTo(s: TasksPageState, kind: TeamPlace, team: SpaceTeam) {
  if (s.scope.kind === "cycle") return kind === "cycles" && s.team?.id === team.id;
  if (s.scope.kind === "view") return kind === "team_views" && s.list.view?.team_id === team.id;
  return sameScope(s.scope, { kind, id: team.id });
}

function TeamRows({
  s,
  team,
  shortcut,
}: {
  s: TasksPageState;
  team: SpaceTeam;
  shortcut?: string;
}) {
  const part = `team:${team.id}`;
  const open = sidebarParts.useOpen(part);
  const setup = s.data.setups.find((item) => item.team_id === team.id);
  const checkout = useProjectCheckout(team.id);
  const has: Partial<Record<TeamPlace, boolean>> = {
    triage: Boolean(setup?.triage),
    cycles: Boolean(setup?.cycle_weeks),
    repository: Boolean(projectRepositoryPort.maybe()) && Boolean(team.repository_url || checkout),
  };
  const waiting = setup?.triage
    ? s.data.tasks.filter((task) => task.team_id === team.id && task.status === "triage").length
    : 0;
  const rows = teamRows.filter(({ kind }) => has[kind] ?? true);
  const here = rows.some(({ kind }) => leadsTo(s, kind, team));
  return (
    <div data-reorder-item={team.id} className="grid gap-0.5">
      <PlaceRow
        icon={<TeamMark setups={s.data.setups} teamId={team.id} />}
        label={team.name}
        bright={here}
        aria-expanded={open}
        shortcut={shortcut}
        fold
        menu={() => <TeamMenuItems s={s} team={team} />}
        data-reorder-handle=""
        onClick={() => sidebarParts.toggle(part)}
      />
      {open ? (
        <NavBranch under="glyph">
          {rows.map(({ kind, label, Icon }) => (
            <PlaceRow
              key={kind}
              inset
              icon={Icon}
              label={label}
              current={leadsTo(s, kind, team)}
              count={kind === "triage" ? waiting : 0}
              countLabel="in triage"
              onClick={() => s.go({ kind, id: team.id } as TaskScope)}
            />
          ))}
        </NavBranch>
      ) : null}
    </div>
  );
}

/** The teams the person is in, and the one they are looking around in. */
export function SidebarTeams({ s }: { s: TasksPageState }) {
  const { ownTeams, team, data, place, maker } = s;
  const visiting = team && !team.role ? team : undefined;
  const move = (id: string, targetId: string, after: boolean) => {
    const rest = data.teams.filter((item) => item.id !== id).map((item) => item.id);
    rest.splice(rest.indexOf(targetId) + (after ? 1 : 0), 0, id);
    if (rest.join() === data.teams.map((item) => item.id).join()) return;
    data.orderTeams(rest);
    void tasksAPI.reorderTeams(place, rest).catch((error: unknown) => {
      data.reloadTeams();
      failed("The teams couldn't be reordered.")(error);
    });
  };
  const reorder = usePointerReorder({
    scope: `tasks-teams:${place}`,
    axis: "y",
    hitArea: "header",
    getDrag: (id) => {
      const moved = maker && ownTeams.find((item) => item.id === id);
      return moved ? { id, label: moved.name } : null;
    },
    onDrop: (drag, target, after) => move(drag.id, target, after),
    onKeyboardMove: (id, direction) => {
      const beside = ownTeams[ownTeams.findIndex((item) => item.id === id) + direction];
      if (beside) move(id, beside.id, direction > 0);
    },
  });
  return (
    <>
      <PlaceSection
        part="teams"
        name="Your teams"
        tools={
          maker ? (
            <IconButton label="New team" onClick={() => s.setMakingTeam(true)}>
              <Plus />
            </IconButton>
          ) : null
        }
      >
        <div {...reorder} className="grid gap-0.5">
          {ownTeams.map((item, at) => (
            <TeamRows
              key={item.id}
              s={s}
              team={item}
              shortcut={at < 9 ? `⌃⇧${at + 1}` : undefined}
            />
          ))}
        </div>
        {ownTeams.length || !data.teamsReady ? null : (
          <PlaceRow
            icon={data.teams.length ? Eye : Plus}
            label={data.teams.length ? "Find a team" : "New team"}
            onClick={() => (data.teams.length ? s.go({ kind: "teams" }) : s.setMakingTeam(true))}
          />
        )}
      </PlaceSection>
      {visiting ? (
        <PlaceSection part="exploring" name="Exploring">
          <TeamRows key={visiting.id} s={s} team={visiting} />
        </PlaceSection>
      ) : null}
    </>
  );
}
