import { cycleName } from "@misty/work/tasks/cycles";
import { useMemo } from "react";
import { useShallow } from "zustand/react/shallow";
import { isActive, useTasks } from "@/model/task_store";

/** What the open list's teams plan their work with. A list doesn't offer to group or narrow by what none of them uses. */
export function usePlanning() {
  const { scope, teams, setups, projects, cycles } = useTasks(useShallow(({ scope, teams, setups, projects, cycles }) => ({ scope, teams, setups, projects, cycles })));
  return useMemo(() => {
    const inside = teams.filter((team) => isActive(team) && (scope === "all" || team.id === scope));
    const has = (teamId: string) => inside.some((team) => team.id === teamId);
    const shared = projects.filter((project) => !project.archived_at && project.team_ids.some(has));
    // Every team counts its own cycles from one.
    const named = cycles.flatMap((cycle) => {
      const team = inside.find((item) => item.id === cycle.team_id);
      return team ? [scope === "all" ? { ...cycle, name: `${team.key} ${cycleName(cycle)}` } : cycle] : [];
    });
    const scales = new Set(setups.flatMap(({ team_id, estimates }) => (estimates && has(team_id) ? [estimates] : [])));
    const used: Partial<Record<string, boolean>> = {
      project: shared.length > 0,
      milestone: shared.some((project) => project.milestones.length > 0),
      cycle: named.length > 0,
      estimate: scales.size > 0,
    };
    return { projects: shared, cycles: named, estimates: scales.size === 1 ? [...scales][0] : undefined, uses: (fact: string) => used[fact] ?? true };
  }, [cycles, projects, scope, setups, teams]);
}
