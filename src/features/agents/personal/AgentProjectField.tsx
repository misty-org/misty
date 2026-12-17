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
import { useAgentAccountId } from "./agent_account";

interface AgentProject {
  id: string;
  name: string;
  archived_at?: string;
}

const message = (reason: unknown) => (reason instanceof Error ? reason.message : String(reason));

const noProject = "__no_project__";

export function useAgentProjects(spaceId: string) {
  const account = useAgentAccountId();
  const scope = JSON.stringify([account, spaceId]);
  const [result, setResult] = useState<{
    scope: string;
    projects?: AgentProject[];
    error?: string;
  }>();
  const [tick, setTick] = useState(0);
  useEffect(() => {
    if (!spaceId) return;
    let live = true;
    setResult(undefined);
    spacesGateway
      .get()
      .spaceRequest<{ projects: AgentProject[] }>(`/spaces/${encodeURIComponent(spaceId)}/projects`)
      .then((found) => {
        const active = found.projects.filter((project) => !project.archived_at);
        if (live) setResult({ scope, projects: active });
      })
      .catch((reason) => {
        if (live) setResult({ scope, error: message(reason) });
      });
    return () => {
      live = false;
    };
  }, [spaceId, tick, scope]);
  const retry = useCallback(() => setTick((now) => now + 1), []);
  const current = result?.scope === scope ? result : undefined;
  return { projects: current?.projects, error: current?.error ?? "", retry };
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
  if (!props.spaceId) return <NoSpaceForAgent onNewSpace={props.onNewProject} />;
  if (error)
    return (
      <PaneLoading row label="Loading projects" what="the projects" error={error} onRetry={retry} />
    );
  if (!projects) return <PaneLoading row label="Loading projects" />;
  if (!projects.length)
    return (
      <Field label="Project (optional)">
        <Button
          aria-label="New project"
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
    <Field label="Project (optional)">
      <Select
        value={value || noProject}
        onValueChange={(id) => onChange(id === noProject ? "" : id)}
      >
        <SelectTrigger aria-label="Project">
          <SelectValue />
        </SelectTrigger>
        <SelectContent>
          <SelectItem value={noProject} label="No project" />
          {projects.map((project) => (
            <SelectItem key={project.id} value={project.id} label={project.name} />
          ))}
        </SelectContent>
      </Select>
    </Field>
  );
}
