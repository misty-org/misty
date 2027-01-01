import { Copy, Pencil, Star, StarOff, Trash2, User, Users } from "lucide-react";
import { MenuItem, MenuSeparator, notify } from "@misty-ui/desktop";
import type { SavedView } from "@misty/core/tasks/projectTypes";
import { failed } from "./taskErrors";
import { tasksAPI } from "./tasksApi";
import type { TasksPageState } from "./useTasksPageState";

/** Makes the same view again, under a name of its own or after it was deleted. */
export const makeAgain = (s: TasksPageState, view: SavedView, name = view.name) =>
  tasksAPI
    .createView(s.place, {
      name,
      kind: view.kind,
      shared: view.shared,
      description: view.description,
      icon: view.icon,
      tone: view.tone,
      config: view.config,
      team_id: view.team_id,
      project_id: view.project_id,
    })
    .then((made) => {
      s.work.placeView(made);
      return made;
    });

/** What can be done with a saved view, wherever it is listed. */
export function ViewMenuItems({ s, view }: { s: TasksPageState; view: SavedView }) {
  const starred = s.work.isFavorite("view", view.id);
  const share = (shared: boolean) =>
    void s.work.changeView(view, { shared }).then(
      () =>
        notify({
          message: shared ? `Everyone can use ${view.name}` : `Only you see ${view.name} now`,
          action: { label: "Undo", onSelect: () => share(!shared) },
        }),
      () => undefined,
    );
  const remove = () =>
    void tasksAPI.deleteView(s.place, view.id).then(() => {
      s.work.reload(["views", "favorites"]);
      notify({
        message: `Deleted ${view.name}`,
        action: {
          label: "Undo",
          onSelect: () => void makeAgain(s, view).catch(failed("The view couldn't be put back.")),
        },
      });
    }, failed("The view couldn't be deleted."));
  return (
    <>
      <MenuItem
        icon={starred ? StarOff : Star}
        label={starred ? "Remove from favorites" : "Add to favorites"}
        onSelect={() => s.work.toggleFavorite("view", view.id)}
      />
      {view.can_manage ? (
        <MenuItem
          icon={Pencil}
          label="Edit view"
          onSelect={() =>
            s.setMakingView({ kind: view.kind, name: view.name, config: view.config, view })
          }
        />
      ) : null}
      <MenuItem
        icon={Copy}
        label="Duplicate view"
        onSelect={() =>
          void makeAgain(s, view, `${view.name} copy`).then(
            (made) => s.go({ kind: "view", id: made.id }),
            failed("The view couldn't be copied."),
          )
        }
      />
      {view.can_manage ? (
        <>
          <MenuItem
            icon={view.shared ? User : Users}
            label={view.shared ? "Keep to yourself" : "Share with everyone"}
            onSelect={() => share(!view.shared)}
          />
          <MenuSeparator />
          <MenuItem icon={Trash2} label="Delete view" danger onSelect={remove} />
        </>
      ) : null}
    </>
  );
}
