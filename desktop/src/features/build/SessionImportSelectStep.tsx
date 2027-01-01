import type { ReactNode } from "react";
import { History, RefreshCw } from "lucide-react";
import {
  AgentLogo,
  Badge,
  Button,
  Checkbox,
  ChoiceGroup,
  DialogBody,
  DialogFooter,
  EmptyState,
  ErrorState,
  ListRow,
  PaneLoading,
  RowGroup,
  SearchField,
  SectionHeading,
  Text,
} from "@misty-ui/desktop";
import {
  cliEngineDisplayName,
  cliSessionKey,
  type CliSessionEngine,
  type CliSessionFolderGroup,
  type DiscoveredCliSession,
} from "@api/native/sessionImport";

export type EngineFilter = "all" | CliSessionEngine;
export type ImportView = "chats" | "setup";

function sessionDescription(session: DiscoveredCliSession): string {
  const turns = session.turnCount === 1 ? "1 turn" : `${session.turnCount} turns`;
  const parts = [cliEngineDisplayName(session.engine), turns];
  if (session.model) parts.push(session.model);
  return parts.join(", ");
}

export function SessionImportSelectStep(props: {
  embedded?: boolean;
  view: ImportView;
  onViewChange: (next: ImportView) => void;
  /** The skills, instructions and MCP servers to pick from. */
  setup: ReactNode;
  /** Shown under both lists. */
  earlier: ReactNode;
  setupCount: number;
  engineFilter: EngineFilter;
  onEngineFilterChange: (next: EngineFilter) => void;
  showImported: boolean;
  onShowImportedChange: (next: boolean) => void;
  query: string;
  onQueryChange: (next: string) => void;
  visibleImportableCount: number;
  allVisibleSelected: boolean;
  onToggleAllVisible: (checked: boolean) => void;
  selectedCount: number;
  totalSessions: number;
  warnings: readonly string[];
  loading: boolean;
  discoverError: string | null;
  onRefresh: () => void;
  groups: readonly CliSessionFolderGroup[];
  selectedKeys: ReadonlySet<string>;
  onToggleFolderGroup: (sessions: readonly DiscoveredCliSession[], checked: boolean) => void;
  onToggleSession: (session: DiscoveredCliSession) => void;
  onOpenExisting: (conversationId: string) => void;
  onCancel: () => void;
  onContinue: () => void;
}) {
  const content = (
    <>
      {props.view === "chats"
        ? props.warnings.map((warning) => (
            <Text key={warning} size="caption" tone="muted" wrap>
              {warning}
            </Text>
          ))
        : null}
      {props.view === "setup" ? (
        props.setup
      ) : props.loading ? (
        <PaneLoading label="Local CLI sessions" inline />
      ) : props.discoverError ? (
        <ErrorState
          inline
          title="Could not read local sessions"
          line={props.discoverError}
          action={{ label: "Try again", onClick: props.onRefresh }}
        />
      ) : props.groups.length === 0 ? (
        <EmptyState
          inline
          icon={History}
          title={
            props.totalSessions === 0
              ? "No agent sessions found"
              : "No matching sessions"
          }
        />
      ) : (
        props.groups.map((group) => {
          const groupImportable = group.sessions.filter((s) => !s.alreadyImported);
          const groupAllSelected =
            groupImportable.length > 0 &&
            groupImportable.every((s) => props.selectedKeys.has(cliSessionKey(s)));
          return (
            <div key={group.key} className="grid gap-1">
              <div className="flex items-center justify-between gap-2">
                <div className="grid min-w-0 flex-1 gap-0.5">
                  <SectionHeading title={group.folderName} kind="label" />
                  <Text size="caption" tone="muted" className="px-0.5">
                    {group.folder || "No recorded project folder"}
                  </Text>
                </div>
                {groupImportable.length > 0 ? (
                  <Button
                    type="button"
                    size="sm"
                    variant="quiet"
                    onClick={() => props.onToggleFolderGroup(group.sessions, !groupAllSelected)}
                  >
                    {groupAllSelected ? "Deselect folder" : "Select folder"}
                  </Button>
                ) : null}
              </div>
              <RowGroup>
                {group.sessions.map((session) => {
                  const key = cliSessionKey(session);
                  const checked = props.selectedKeys.has(key);
                  return (
                    <ListRow
                      key={key}
                      label={session.title}
                      description={sessionDescription(session)}
                      badge={
                        session.alreadyImported ? (
                          <Badge tone="green">Imported</Badge>
                        ) : !session.folderExists ? (
                          <Badge tone="amber">Folder missing</Badge>
                        ) : undefined
                      }
                      state={{ kind: "time", at: session.updatedAtMs }}
                      onOpen={() => {
                        if (session.alreadyImported && session.existingConversationId) {
                          props.onOpenExisting(session.existingConversationId);
                        } else {
                          props.onToggleSession(session);
                        }
                      }}
                      trailing={
                        session.alreadyImported && session.existingConversationId ? (
                          <Button
                            type="button"
                            size="sm"
                            variant="quiet"
                            onClick={(event) => {
                              event.stopPropagation();
                              props.onOpenExisting(session.existingConversationId!);
                            }}
                          >
                            Open
                          </Button>
                        ) : (
                          <Checkbox
                            aria-label={`Select ${session.title}`}
                            checked={checked}
                            onClick={(event) => event.stopPropagation()}
                            onCheckedChange={() => props.onToggleSession(session)}
                          />
                        )
                      }
                    />
                  );
                })}
              </RowGroup>
            </div>
          );
        })
      )}
      {props.earlier}
    </>
  );

  return (
    <>
      {!props.embedded ? (
        <div className="shrink-0">
          <ChoiceGroup
            label="What to import"
            size="sm"
            value={props.view}
            onChange={props.onViewChange}
            options={[
              { value: "chats", label: "Chats" },
              { value: "setup", label: "Skills, instructions and MCP" },
            ]}
          />
        </div>
      ) : null}
      {props.view === "chats" ? (
        <div className="grid shrink-0 gap-2">
          <div className="flex items-center justify-between gap-2">
            <ChoiceGroup
              label="Filter sessions by engine"
              size="sm"
              value={props.engineFilter}
              onChange={props.onEngineFilterChange}
              options={[
                { value: "all", label: "All" },
                { value: "claude", label: "Claude", icon: <AgentLogo agent="claude" /> },
                { value: "codex", label: "Codex", icon: <AgentLogo agent="codex" /> },
                { value: "gemini", label: "Gemini", icon: <AgentLogo agent="gemini" /> },
                { value: "opencode", label: "OpenCode", icon: <AgentLogo agent="opencode" /> },
                { value: "cursor", label: "Cursor", icon: <AgentLogo agent="cursor" /> },
                { value: "cline", label: "Cline", icon: <AgentLogo agent="cline" /> },
              ]}
            />
            <label className="flex items-center gap-2">
              <Checkbox
                checked={props.showImported}
                onCheckedChange={(checked) => props.onShowImportedChange(checked === true)}
              />
              <Text size="meta" tone="muted">
                Show imported
              </Text>
            </label>
          </div>
          <SearchField
            wide
            value={props.query}
            onChange={(event) => props.onQueryChange(event.target.value)}
            onClear={() => props.onQueryChange("")}
            placeholder="Search sessions by title, prompt, or folder"
            aria-label="Search local sessions"
          />
          {props.visibleImportableCount > 0 ? (
            <div className="flex items-center justify-between gap-2">
              <label className="flex items-center gap-2">
                <Checkbox
                  checked={props.allVisibleSelected}
                  onCheckedChange={(checked) => props.onToggleAllVisible(checked === true)}
                />
                <Text size="meta">Select all visible ({props.visibleImportableCount})</Text>
              </label>
              <Text size="meta" tone="muted">
                {props.selectedCount} selected
              </Text>
            </div>
          ) : null}
        </div>
      ) : null}

      {props.embedded ? (
        <div className="grid gap-4 py-1">{content}</div>
      ) : (
        <>
          <DialogBody className="grid gap-4 py-1">{content}</DialogBody>
          <DialogFooter
            start={
              <div className="flex items-center gap-2">
                <Button
                  type="button"
                  size="sm"
                  variant="quiet"
                  disabled={props.loading}
                  onClick={props.onRefresh}
                >
                  <RefreshCw />
                  Refresh
                </Button>
                <Text size="meta" tone="muted">
                  {props.selectedCount + props.setupCount} selected
                </Text>
              </div>
            }
          >
            <Button type="button" size="md" variant="secondary" onClick={props.onCancel}>
              Cancel
            </Button>
            <Button
              type="button"
              size="md"
              variant="primary"
              disabled={props.selectedCount + props.setupCount === 0}
              onClick={props.onContinue}
            >
              Continue
            </Button>
          </DialogFooter>
        </>
      )}
    </>
  );
}
