import { FolderSearch, RefreshCw } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  EmptyState,
  ErrorState,
  Mark,
  PaneLoading,
  RowGroup,
  RowItem,
  SearchField,
  Surface,
  Text,
} from "@misty-ui/desktop";
import type { DiscoveredAgentProject } from "@api/native/sessionImport";

export interface AgentProjectsImportPanelProps {
  projects: readonly DiscoveredAgentProject[];
  existingPaths: ReadonlySet<string>;
  selectedPaths: ReadonlySet<string>;
  query: string;
  onQueryChange: (value: string) => void;
  loading: boolean;
  error: string | null;
  warnings: readonly string[];
  onToggle: (path: string) => void;
  onToggleAll: (checked: boolean) => void;
  onRefresh: () => void;
  onScanFolder: () => void;
}

function sourceSummary(project: DiscoveredAgentProject): string {
  const parts: string[] = [];
  if (project.sources.length) parts.push(`From ${project.sources.join(", ")}`);
  if (project.worktreeCount > 0) {
    parts.push(
      `${project.worktreeCount} worktree${project.worktreeCount === 1 ? "" : "s"} collapsed`,
    );
  }
  if (project.instructionFiles.length > 0) {
    parts.push(project.instructionFiles.slice(0, 2).join(", "));
  }
  return parts.join(", ") || project.path;
}

export function AgentProjectsImportPanel({
  projects,
  existingPaths,
  selectedPaths,
  query,
  onQueryChange,
  loading,
  error,
  warnings,
  onToggle,
  onToggleAll,
  onRefresh,
  onScanFolder,
}: AgentProjectsImportPanelProps) {
  const q = query.trim().toLowerCase();
  const visible = projects.filter((project) => {
    if (!q) return true;
    const hay =
      `${project.name} ${project.path} ${project.sources.join(" ")} ${project.instructionFiles.join(" ")}`.toLowerCase();
    return hay.includes(q);
  });
  const importable = visible.filter((p) => !existingPaths.has(p.path));
  const allSelected = importable.length > 0 && importable.every((p) => selectedPaths.has(p.path));

  return (
    <div className="grid gap-3">
      <div className="flex items-center gap-2">
        <SearchField
          wide
          value={query}
          onChange={(e) => onQueryChange(e.target.value)}
          placeholder="Filter discovered projects"
        />
        <Button variant="secondary" icon={FolderSearch} onClick={onScanFolder}>
          Scan folder
        </Button>
        <Button variant="quiet" icon={RefreshCw} disabled={loading} onClick={onRefresh}>
          Refresh
        </Button>
      </div>

      {warnings.length > 0 ? (
        <Surface tone="faint" radius="md" className="grid gap-1 p-2.5">
          {warnings.map((w) => (
            <Text key={w} size="meta" tone="muted" wrap>
              {w}
            </Text>
          ))}
        </Surface>
      ) : null}

      {loading ? (
        <PaneLoading label="Scanning local projects" inline />
      ) : error ? (
        <ErrorState
          inline
          title="Could not scan projects"
          line={error}
          action={{ label: "Try again", onClick: onRefresh }}
        />
      ) : visible.length === 0 ? (
        <EmptyState
          inline
          title="No local projects found"
          line="Scan a parent folder to discover Git repositories and agent instruction files."
          action={{ label: "Scan folder", onClick: onScanFolder }}
        />
      ) : (
        <>
          <div className="flex items-center justify-between gap-2">
            <label className="flex items-center gap-2">
              <Checkbox
                checked={allSelected}
                disabled={importable.length === 0}
                onCheckedChange={(checked) => onToggleAll(Boolean(checked))}
              />
              <Text size="meta" tone="muted">
                Select all ({importable.length} available)
              </Text>
            </label>
            <Text size="meta" tone="muted">
              {selectedPaths.size} selected
            </Text>
          </div>

          <RowGroup>
            {visible.map((project) => {
              const alreadyInBuild = existingPaths.has(project.path);
              const checked = selectedPaths.has(project.path);
              return (
                <RowItem key={project.path} multiline hover="row">
                  <Checkbox
                    checked={alreadyInBuild || checked}
                    disabled={alreadyInBuild}
                    aria-label={`Select ${project.name}`}
                    onCheckedChange={() => onToggle(project.path)}
                  />
                  <div className="grid min-w-0 flex-1 gap-0.5">
                    <div className="flex min-w-0 items-center gap-1.5">
                      <Text size="control" weight="medium" tone="bright" className="min-w-0">
                        {project.name}
                      </Text>
                      {project.sources.slice(0, 3).map((src) => (
                        <Mark key={src} of={src} size={14} />
                      ))}
                      {alreadyInBuild ? <Badge>In Build</Badge> : null}
                      {project.instructionFiles.length > 0 ? (
                        <Badge>{project.instructionFiles[0]}</Badge>
                      ) : null}
                    </div>
                    <Text size="meta" tone="muted">
                      {sourceSummary(project)}
                    </Text>
                  </div>
                </RowItem>
              );
            })}
          </RowGroup>

          {selectedPaths.size > 0 ? (
            <Surface tone="faint" radius="md" className="p-2.5">
              <Text size="meta" tone="muted" wrap>
                Adding selected projects grants Misty access to those folders on this computer.
                External tool files are never modified.
              </Text>
            </Surface>
          ) : null}
        </>
      )}
    </div>
  );
}
