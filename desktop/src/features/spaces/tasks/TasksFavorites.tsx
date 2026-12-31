import { StarOff } from "lucide-react";
import {
  MenuItem,
  TagDot,
  TaskStatusMark,
  usePointerReorder,
  type MenuIcon,
} from "@misty-ui/desktop";
import { cycleName } from "@misty/work/tasks/cycles";
import type { TaskFavorite } from "@misty/work/tasks/projectTypes";
import { sameScope, type TaskScope } from "./taskScope";
import { PlaceRow, PlaceSection } from "./TasksSidebarRow";
import { CycleIcon, ProjectMark, TeamMark, ViewMark } from "./ToneIcon";
import type { TaskPageActions } from "./useTaskPageActions";
import type { TasksPageState } from "./useTasksPageState";

interface FavoriteRow {
  favorite: TaskFavorite;
  icon: MenuIcon;
  label: string;
  scope?: TaskScope;
  open?(): void;
}

/** What a favorite is now, or nothing once it is gone or can't be seen. */
function rowOf(
  s: TasksPageState,
  a: TaskPageActions,
  favorite: TaskFavorite,
): FavoriteRow | undefined {
  const { kind, target_id: id } = favorite;
  const at = (scope: TaskScope, icon: MenuIcon, label: string) => ({
    favorite,
    scope,
    icon,
    label,
  });
  switch (kind) {
    case "project": {
      const project = s.work.projects.find((item) => item.id === id);
      return project && at({ kind, id }, <ProjectMark project={project} />, project.name);
    }
    case "view": {
      const view = s.work.views.find((item) => item.id === id);
      return view && at({ kind, id }, <ViewMark view={view} />, view.name);
    }
    case "team": {
      const team = s.teams.find((item) => item.id === id);
      return team && at({ kind, id }, <TeamMark setups={s.data.setups} teamId={id} />, team.name);
    }
    case "cycle": {
      const cycle = s.work.cycles.find((item) => item.id === id);
      return cycle && at({ kind, id }, CycleIcon, cycleName(cycle));
    }
    case "label": {
      const label = s.data.labels.find((item) => item.id === id);
      return (
        label && {
          favorite,
          icon: <TagDot color={label.tone} label={label.name} />,
          label: label.name,
          open: () => {
            a.narrowTo("labels", id);
          },
        }
      );
    }
    case "task": {
      const task = s.findTask(id);
      if (!task) return undefined;
      return {
        favorite,
        icon: <TaskStatusMark status={task.status} bare />,
        label: `${task.key} ${task.title}`,
        open: () => a.open(task),
      };
    }
  }
}

/** What the person starred, in the order they put it. */
export function SidebarFavorites({ s, a }: { s: TasksPageState; a: TaskPageActions }) {
  const { favorites, setFavorites, toggleFavorite } = s.work;
  const nameOf = (item: TaskFavorite) => `${item.kind}:${item.target_id}`;
  const rows = favorites.flatMap((favorite) => rowOf(s, a, favorite) ?? []);
  const move = (id: string, targetId: string, after: boolean) => {
    const moved = favorites.find((item) => nameOf(item) === id);
    if (!moved || id === targetId) return;
    const rest = favorites.filter((item) => item !== moved);
    rest.splice(rest.findIndex((item) => nameOf(item) === targetId) + (after ? 1 : 0), 0, moved);
    setFavorites(rest);
  };
  const reorder = usePointerReorder({
    scope: `tasks-favorites:${s.place}`,
    axis: "y",
    getDrag: (id) => {
      const row = rows.find((item) => nameOf(item.favorite) === id);
      return row ? { id, label: row.label } : null;
    },
    onDrop: (drag, target, after) => move(drag.id, target, after),
    onKeyboardMove: (id, direction) => {
      const beside = rows[rows.findIndex((item) => nameOf(item.favorite) === id) + direction];
      if (beside) move(id, nameOf(beside.favorite), direction > 0);
    },
  });
  if (!rows.length) return null;
  return (
    <PlaceSection part="favorites" name="Favorites">
      <div {...reorder} className="grid gap-0.5">
        {rows.map(({ favorite, icon, label, scope, open }) => (
          <PlaceRow
            key={nameOf(favorite)}
            icon={icon}
            label={label}
            current={
              scope ? sameScope(s.scope, scope) && !s.pageId : s.pageId === favorite.target_id
            }
            data-reorder-item={nameOf(favorite)}
            data-reorder-handle=""
            onClick={() => (scope ? s.go(scope) : open?.())}
            menu={() => (
              <MenuItem
                icon={StarOff}
                label="Remove from favorites"
                onSelect={() => toggleFavorite(favorite.kind, favorite.target_id)}
              />
            )}
          />
        ))}
      </div>
    </PlaceSection>
  );
}
