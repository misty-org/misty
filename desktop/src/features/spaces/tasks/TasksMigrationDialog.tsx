import { useRef } from "react";
import { Upload } from "lucide-react";
import {
  Badge,
  Button,
  Checkbox,
  Field,
  FieldError,
  FileInput,
  Input,
  MigrationDialog,
  OptionSelect,
  PaneLoading,
  RowGroup,
  RowItem,
  Surface,
  Text,
  type MigrationSourceItem,
} from "@misty/ui";
import { spaceNavigationName } from "@/features/spaces";
import type { TasksPageState } from "./use_tasks_page_state";
import { useTasksMigration, type TasksMigrationSourceId } from "./use_tasks_migration";

const TASK_SOURCES: readonly MigrationSourceItem[] = [
  {
    id: "linear",
    title: "Linear",
    subtitle: "Fetch issues with a personal API token or import a Linear CSV export",
    mark: "linear",
  },
  {
    id: "jira",
    title: "Jira Cloud",
    subtitle: "Connect with site, email, and API token or upload Jira CSV / JSON",
    mark: "jira",
  },
  {
    id: "github",
    title: "GitHub Issues",
    subtitle: "Pull open issues through your local gh CLI checkout",
    mark: "github",
  },
  {
    id: "gitlab",
    title: "GitLab Issues",
    subtitle: "Pull open issues through your local glab CLI checkout",
    mark: "gitlab",
  },
  {
    id: "trello",
    title: "Trello",
    subtitle: "Import board JSON with lists mapped to statuses and checklists preserved",
    mark: "trello",
  },
  {
    id: "csv-json",
    title: "Asana, Notion, Todoist, CSV & Misty JSON",
    subtitle: "Auto-detected file import with interactive CSV column mapping",
    mark: "asana",
  },
];

export function TasksMigrationDialog({ s }: { s: TasksPageState }) {
  const m = useTasksMigration(s);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const teamOptions = s.teams.map((t) => ({ value: t.id, label: t.name }));
  const targetTeam = s.teams.find((t) => t.id === m.teamId) ?? s.teams[0];

  const onFilePicked = async (file: File | undefined) => {
    if (!file) return;
    const text = await file.text();
    m.loadFileText(text);
  };

  const openLiveTrackerLink = () => {
    m.close();
    if (targetTeam) {
      s.go({ kind: "settings", id: targetTeam.id });
    }
  };

  const headerOptions = [
    { value: "__none__", label: "None" },
    ...m.csvHeaders.map((h) => ({ value: h, label: h })),
  ];

  return (
    <MigrationDialog
      open={m.open}
      onOpenChange={(next) => {
        if (!next) m.close();
      }}
      size="lg"
      title="Import tasks"
      description="Bring existing issues into a team in this Space. External tools are read-only."
      contextBadge={spaceNavigationName(s.space)}
      sources={TASK_SOURCES}
      selectedSourceId={m.source}
      onSelectSource={(next) => m.setSource(next as TasksMigrationSourceId | null)}
      busy={m.loading || m.importing}
      pickerFooterStart={
        targetTeam ? (
          <Button variant="quiet" onClick={openLiveTrackerLink}>
            Link tracker live instead
          </Button>
        ) : undefined
      }
      confirmLabel={`Import ${m.selectedIdx.size || ""} task${m.selectedIdx.size === 1 ? "" : "s"}`.trim()}
      confirmDisabled={!m.teamId || m.selectedIdx.size === 0 || Boolean(m.lastBatchId)}
      hideConfirm={Boolean(m.lastBatchId)}
      onConfirm={() => void m.handleImport()}
      onUndo={m.lastBatchId ? () => void m.handleUndo() : undefined}
    >
      <div className="grid gap-3">
        <Surface tone="faint" radius="md" className="grid gap-2 p-3 sm:grid-cols-2">
          <div className="grid gap-0.5">
            <Text size="caption" tone="muted">
              Target Space
            </Text>
            <Text size="control" weight="medium" tone="bright">
              {spaceNavigationName(s.space)}
            </Text>
          </div>
          <Field label="Target team">
            <OptionSelect
              aria-label="Target team"
              value={m.teamId}
              options={teamOptions}
              onValueChange={m.setTeamId}
            />
          </Field>
        </Surface>

        <FileInput
          ref={fileInputRef}
          accept=".csv,.json,text/csv,application/json"
          onChange={(e) => {
            void onFilePicked(e.target.files?.[0]);
            e.target.value = "";
          }}
        />

        {m.source === "linear" || m.source === "jira" ? (
          <div className="grid gap-2.5">
            {m.source === "jira" ? (
              <div className="grid gap-2 sm:grid-cols-2">
                <Field label="Jira Cloud site URL">
                  <Input
                    value={m.jiraSiteUrl}
                    placeholder="https://your-org.atlassian.net"
                    onChange={(e) => m.setJiraSiteUrl(e.target.value)}
                  />
                </Field>
                <Field label="Account email">
                  <Input
                    value={m.jiraEmail}
                    placeholder="you@company.com"
                    onChange={(e) => m.setJiraEmail(e.target.value)}
                  />
                </Field>
              </div>
            ) : null}
            <div className="grid gap-2 sm:grid-cols-2">
              <Field label={m.source === "linear" ? "Personal API token" : "Jira API token"}>
                <Input
                  type="password"
                  value={m.apiToken}
                  placeholder="Optional if already connected on this device"
                  onChange={(e) => m.setApiToken(e.target.value)}
                />
              </Field>
              <Field label="Filter query (optional)">
                <Input
                  value={m.searchQuery}
                  placeholder="Search issues"
                  onChange={(e) => m.setSearchQuery(e.target.value)}
                />
              </Field>
            </div>
            <div className="flex items-center gap-2">
              <Button
                variant="secondary"
                disabled={m.loading}
                onClick={() => void m.fetchTrackerIssues(m.source === "linear" ? "linear" : "jira")}
              >
                Fetch issues
              </Button>
              <Button
                variant="quiet"
                icon={Upload}
                onClick={() => fileInputRef.current?.click()}
              >
                Or upload CSV / JSON
              </Button>
            </div>
          </div>
        ) : m.source === "github" || m.source === "gitlab" ? (
          <div className="grid gap-2.5">
            <div className="grid gap-2 sm:grid-cols-2">
              <Field label="Linked repository">
                <OptionSelect
                  aria-label="Linked repository"
                  value={m.selectedRepoPath}
                  options={m.linkedRepos}
                  placeholder="No linked team repositories"
                  onValueChange={m.setSelectedRepoPath}
                />
              </Field>
              <Field label="Filter query (optional)">
                <Input
                  value={m.searchQuery}
                  placeholder="Filter open issues"
                  onChange={(e) => m.setSearchQuery(e.target.value)}
                />
              </Field>
            </div>
            <div>
              <Button
                variant="secondary"
                disabled={m.loading || !m.selectedRepoPath}
                onClick={() => void m.fetchForgeIssues()}
              >
                Load open issues
              </Button>
            </div>
          </div>
        ) : (
          <div className="flex items-center gap-2">
            <Button
              variant="secondary"
              icon={Upload}
              onClick={() => fileInputRef.current?.click()}
            >
              Choose export file
            </Button>
            {m.detectedFormat ? <Badge>{m.detectedFormat}</Badge> : null}
          </div>
        )}

        {m.csvHeaders.length > 0 && m.csvMapping ? (
          <Surface tone="faint" radius="md" className="grid gap-2 p-3 sm:grid-cols-3">
            <Field label="Title column">
              <OptionSelect
                aria-label="Title column"
                value={m.csvMapping.title}
                options={m.csvHeaders.map((h) => ({ value: h, label: h }))}
                onValueChange={(value) => m.updateCsvMapping({ title: value })}
              />
            </Field>
            <Field label="Status column">
              <OptionSelect
                aria-label="Status column"
                value={m.csvMapping.status ?? "__none__"}
                options={headerOptions}
                onValueChange={(value) =>
                  m.updateCsvMapping({ status: value === "__none__" ? undefined : value })
                }
              />
            </Field>
            <Field label="Priority column">
              <OptionSelect
                aria-label="Priority column"
                value={m.csvMapping.priority ?? "__none__"}
                options={headerOptions}
                onValueChange={(value) =>
                  m.updateCsvMapping({ priority: value === "__none__" ? undefined : value })
                }
              />
            </Field>
          </Surface>
        ) : null}

        {m.error ? <FieldError message={m.error} /> : null}
        {m.loading ? <PaneLoading label="Loading issues" inline /> : null}

        {m.lastBatchId ? (
          <Surface tone="faint" radius="md" className="p-3">
            <Text size="meta" tone="bright" wrap>
              Imported {m.importedCount} task{m.importedCount === 1 ? "" : "s"} into{" "}
              {targetTeam?.name ?? "your team"}. Use Undo import to remove this batch.
            </Text>
          </Surface>
        ) : m.rows.length > 0 ? (
          <div className="grid gap-2">
            <div className="flex items-center justify-between gap-2">
              <label className="flex items-center gap-2">
                <Checkbox
                  checked={m.selectedIdx.size === m.rows.length}
                  onCheckedChange={(checked) =>
                    m.setSelectedIdx(checked ? new Set(m.rows.map((_, i) => i)) : new Set())
                  }
                />
                <Text size="meta" tone="muted">
                  Select all ({m.rows.length})
                </Text>
              </label>
              <Text size="meta" tone="muted">
                {m.selectedIdx.size} selected
              </Text>
            </div>
            <RowGroup>
              {m.rows.slice(0, 100).map((row, idx) => (
                <RowItem key={`${row.sourceKey ?? idx}:${row.title}`} multiline hover="row">
                  <Checkbox
                    checked={m.selectedIdx.has(idx)}
                    aria-label={`Select ${row.title}`}
                    onCheckedChange={() =>
                      m.setSelectedIdx((prev) => {
                        const next = new Set(prev);
                        if (next.has(idx)) next.delete(idx);
                        else next.add(idx);
                        return next;
                      })
                    }
                  />
                  <div className="grid min-w-0 flex-1 gap-0.5">
                    <div className="flex min-w-0 items-center gap-1.5">
                      {row.sourceKey ? (
                        <Text size="caption" tone="muted">
                          {row.sourceKey}
                        </Text>
                      ) : null}
                      <Text size="control" weight="medium" tone="bright" className="min-w-0">
                        {row.title}
                      </Text>
                    </div>
                    <Text size="caption" tone="muted">
                      {[row.status, row.priority && row.priority !== "none" ? row.priority : null, row.due_on]
                        .filter(Boolean)
                        .join(", ")}
                    </Text>
                  </div>
                </RowItem>
              ))}
            </RowGroup>
          </div>
        ) : null}
      </div>
    </MigrationDialog>
  );
}
