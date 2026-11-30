import { CircleUserRound, Plus } from "lucide-react";
import {
  NavList,
  NavRow,
  OverflowFadeText,
  RingMeter,
  SectionHeading,
  spaceIcons,
} from "@misty/ui";
import type { SpaceProject } from "./task_types";

const ProjectsIcon = spaceIcons.projects;

export type TaskScope = { kind: "mine" } | { kind: "all" } | { kind: "project"; id: string };

export function scopeKey(scope: TaskScope) {
  return scope.kind === "project" ? scope.id : scope.kind;
}

export function TasksRail({
  scope,
  projects,
  onScope,
  onNewProject,
}: {
  scope: TaskScope;
  projects: SpaceProject[];
  onScope(scope: TaskScope): void;
  onNewProject(): void;
}) {
  const live = projects.filter((project) => !project.archived_at);
  return (
    <nav
      aria-label="Projects"
      className="grid size-full content-start gap-3 overflow-y-auto px-3 py-4"
    >
      <NavList>
        <NavRow current={scope.kind === "mine"} onClick={() => onScope({ kind: "mine" })}>
          <CircleUserRound />
          <OverflowFadeText>My tasks</OverflowFadeText>
        </NavRow>
        <NavRow current={scope.kind === "all"} onClick={() => onScope({ kind: "all" })}>
          <ProjectsIcon />
          <OverflowFadeText>All tasks</OverflowFadeText>
        </NavRow>
      </NavList>
      <div className="flex flex-col">
        <SectionHeading
          title="Projects"
          strong
          action={{ label: "New project", icon: Plus, onSelect: onNewProject }}
        />
        <NavList>
          {live.map((project) => {
            const share = project.task_count ? project.done_count / project.task_count : 0;
            return (
              <NavRow
                key={project.id}
                current={scope.kind === "project" && scope.id === project.id}
                onClick={() => onScope({ kind: "project", id: project.id })}
              >
                <OverflowFadeText className="flex-1">{project.name}</OverflowFadeText>
                <RingMeter value={project.task_count ? share : undefined} high={0.75} />
              </NavRow>
            );
          })}
        </NavList>
      </div>
    </nav>
  );
}
