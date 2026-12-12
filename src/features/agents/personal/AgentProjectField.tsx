import { useCallback, useEffect, useState } from "react";
import {
  Button,
  EmptyState,
  Field,
  PaneLoading,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
} from "@misty/ui";
import { requestOpenProjects } from "@/shared/lib/open_projects";
import { requestNewSpace } from "@/shared/lib/new_space";
import { spacesGateway } from "@/features/agents/spaces-gateway/spaces_gateway";

interface AgentProject {
  id: string;
  name: string;
  archived_at?: string;
}

const message = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

const projectsCache = new Map<string, AgentProject[]>();

export function useAgentProjects(spaceId: string) {
  const [projects, setProjects] = useState<AgentProject[] | undefined>(() =>
    spaceId ? projectsCache.get(spaceId) : undefined,
  );
  const [error, setError] = useState("");
  const [tick, setTick] = useState(0);
  useEffect(() => {
    if (!spaceId) return;
    const cached = projectsCache.get(spaceId);
    if (cached) setProjects(cached);
    let live = true;
    setError("");
    spacesGateway
      .get()
      .spaceRequest<{ projects: AgentProject[] }>(`/spaces/${encodeURIComponent(spaceId)}/projects`)
      .then((found) => {
        const active = found.projects.filter((project) => !project.archived_at);
        projectsCache.set(spaceId, active);
        if (live) setProjects(active);
      })
      .catch((reason) => {
        if (live && !projectsCache.has(spaceId)) setError(message(reason));
      });
    return () => {
      live = false;
    };
  }, [spaceId, tick]);
  const retry = useCallback(() => setTick((now) => now + 1), []);
  return { projects, error, retry };
}

export function NoSpaceForAgent(props: { onNewSpace(): void }) {
  return (
    <EmptyState
      inline
      title="No Spaces yet"
      action={{
        label: "New Space",
        onClick: () => {
          props.onNewSpace();
          requestNewSpace();
        },
      }}
    />
  );
}

export function AgentProjectField(props: {
  spaceId: string;
  value: string;
  onChange(projectId: string): void;
  onNewProject(): void;
}) {
  const { projects, error, retry } = useAgentProjects(props.spaceId);
  const { value, onChange } = props;
  useEffect(() => {
    const first = projects?.[0];
    if (projects && first && !projects.some((project) => project.id === value)) onChange(first.id);
  }, [projects, value, onChange]);
  if (!props.spaceId) return <NoSpaceForAgent onNewSpace={props.onNewProject} />;
  if (error)
    return (
      <PaneLoading row label="Loading projects" what="the projects" error={error} onRetry={retry} />
    );
  if (!projects) return <PaneLoading row label="Loading projects" />;
  if (!projects.length)
    return (
      <Field label="Project">
        <Button
          variant="secondary"
          onClick={() => {
            props.onNewProject();
            requestOpenProjects();
          }}
        >
          New project
        </Button>
      </Field>
    );
  return (
    <Field label="Project">
      <Select value={value} onValueChange={onChange}>
        <SelectTrigger aria-label="Project">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          {projects.map((project) => (
            <SelectItem key={project.id} value={project.id} label={project.name} />
          ))}
        </SelectContent>
      </Select>
    </Field>
  );
}
