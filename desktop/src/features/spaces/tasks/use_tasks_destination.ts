import { useEffect, useRef } from "react";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { inTeam } from "./task_scope";
import type { TasksPageState, TasksSurface } from "./use_tasks_page_state";

const surfaceNames: readonly string[] = ["prs", "issues"];
const isSurface = (name: string | null): name is TasksSurface =>
  name !== null && surfaceNames.includes(name);

/**
 * Goes where a link leads, once. Then the page's own controls say what it shows, even when the
 * lists are read again.
 */
export function useTasksDestination(s: TasksPageState) {
  const { data, work, scope, teams, go, setWanted, setMakingProject } = s;
  const { location, consumeDestination, startTask, maker, setMakingTeam } = s;
  // What the page was at may be gone, or no longer the person's to see.
  useEffect(() => {
    const gone =
      (inTeam(scope) && data.teamsReady && !teams.some((item) => item.id === scope.id)) ||
      (scope.kind === "project" &&
        work.projectsReady &&
        !work.projects.some((item) => item.id === scope.id)) ||
      (scope.kind === "cycle" &&
        work.cyclesReady &&
        !work.cycles.some((item) => item.id === scope.id)) ||
      (scope.kind === "view" &&
        work.viewsReady &&
        !work.views.some((item) => item.id === scope.id));
    if (gone) go({ kind: "mine" });
  }, [scope, teams, data.teamsReady, work, go]);

  const followed = useRef<string | undefined>(undefined);
  useEffect(() => {
    const token = `${location.key} ${location.pathname}${location.search}`;
    if (!data.teamsReady || followed.current === token) return;
    followed.current = token;
    const query = new URLSearchParams(location.search);
    if (query.has("task")) return;
    const target = teams.find((item) => item.id === query.get("team"));
    const asked = query.get("surface");
    const view = query.get("view");
    const project = query.get("project");
    if (project) go({ kind: "project", id: project });
    else if (target) {
      // Changes and commits were here too. A link to them still opens the repository.
      if (isSurface(asked) || asked === "diffs" || asked === "commits") {
        setWanted(isSurface(asked) ? asked : "prs");
        go({ kind: "repository", id: target.id });
      } else
        go({
          kind: asked === "settings" && target.can_manage ? "settings" : "team",
          id: target.id,
        });
    } else if (view === "calendar") requestOpenRoute("/calendar");
    else if (view === "mine" || view === "inbox") go({ kind: view });
    if (query.get("newTask") === "1") startTask(target ? { team_id: target.id } : {});
    else if (query.get("newProject") === "1") setMakingProject({});
    else if (maker && query.get("newTeam") === "1") setMakingTeam(true);
    if (
      view ||
      ["team", "project", "newTeam", "newTask", "newProject"].some((name) => query.has(name))
    )
      consumeDestination();
  }, [
    location.key,
    location.pathname,
    location.search,
    data.teamsReady,
    teams,
    go,
    setWanted,
    startTask,
    maker,
    setMakingTeam,
    setMakingProject,
    consumeDestination,
  ]);
}
