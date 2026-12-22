import { useState, useEffect } from "react";
import { ListFilter, Plus, RefreshCw } from "lucide-react";
import {
  Button,
  DropdownMenu,
  DropdownMenuContent,
  DropdownMenuTrigger,
  ErrorState,
  IconButton,
  MenuItem,
  PaneLoading,
  SearchField,
  Text,
  cn,
} from "@misty/ui";
import { agentThreadPath } from "@/features/agents";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { useSpaceConversationList } from "@/features/spaces/chat/space_conversations_resource";
import { HubAutomation } from "./HubAutomation";
import type { AutomationWorkspace } from "./automation_owners";
import type { AutomationMode } from "./hub_automation";

// Matches Orca's Automations page layout: clean header + "+ New Automation",
// flush "Automations | Runs" underline tabs + Filters & Search, and template empty state.
export function WorkbenchAutomationsPage({
  spaceId,
  workspace,
  mode: requested,
  onModeChange,
  onEditingChange,
}: {
  spaceId: string;
  /** Shows only this workspace's automations. Left out, it shows all of them. */
  workspace?: AutomationWorkspace;
  mode?: AutomationMode;
  onModeChange?: (mode: AutomationMode) => void;
  onEditingChange?: (editing: boolean) => void;
}) {
  const [current, setMode] = useState<AutomationMode>(requested ?? "schedules");
  const [editing, setEditing] = useState(false);
  const [searchQuery, setSearchQuery] = useState("");
  const [createSignal, setCreateSignal] = useState(0);
  // Keep the open editor mounted if history or a command changes the section.
  const mode = editing ? current : (requested ?? current);
  if (mode !== current) setMode(mode);
  useEffect(() => {
    onEditingChange?.(editing);
    return () => onEditingChange?.(false);
  }, [editing, onEditingChange]);
  const { data, error, reload } = useSpaceConversationList(spaceId);
  const channels = (data ?? []).filter(
    (channel) =>
      channel.space_id === spaceId &&
      channel.kind === "agent" &&
      channel.audience === "single" &&
      channel.readable !== false &&
      !channel.archived_at,
  );
  const selectMode = onModeChange ?? setMode;

  return (
    <main
      aria-label="Automations"
      data-automations-page=""
      className="@container/automations flex min-h-0 min-w-0 flex-1 flex-col bg-pane text-[var(--workbench-foreground)]"
    >
      {/* Top Orca Header Band */}
      <div className="flex shrink-0 items-center justify-between gap-3 px-6 pt-4 pb-2">
        <Text size="page" weight="semibold" className="truncate">
          Automations
        </Text>
        <div className="flex shrink-0 items-center gap-2">
          <IconButton label="Refresh automations" onClick={() => void reload({ force: true })}>
            <RefreshCw />
          </IconButton>
          <Button
            size="sm"
            variant="primary"
            icon={Plus}
            disabled={editing}
            onClick={() => {
              if (mode === "runs") selectMode("schedules");
              setCreateSignal((n) => n + 1);
            }}
          >
            New Automation
          </Button>
        </div>
      </div>

      {/* Second Row: Flush Underline Tabs + Filters & Search */}
      <div className="flex shrink-0 items-center justify-between gap-3 border-b-[length:var(--hairline)] border-[var(--workbench-divider)] px-6">
        <div role="radiogroup" aria-label="Automation type" className="flex items-center gap-5">
          {(
            [
              { value: "schedules", label: "Automations" },
              { value: "runs", label: "Runs" },
            ] as const
          ).map((tab) => {
            const active =
              tab.value === "schedules"
                ? mode === "schedules" || mode === "events" || mode === "workflows"
                : mode === "runs";
            return (
              <button
                key={tab.value}
                type="button"
                role="radio"
                aria-checked={active}
                disabled={editing}
                onClick={() => selectMode(tab.value)}
                className={cn(
                  "-mb-px cursor-pointer border-b-2 py-2.5 text-control font-medium transition-colors disabled:opacity-50",
                  active
                    ? "border-[var(--workbench-foreground)] text-[var(--workbench-foreground)]"
                    : "border-transparent text-cream-muted hover:text-[var(--workbench-foreground)]",
                )}
              >
                {tab.label}
              </button>
            );
          })}
        </div>

        <div className="flex shrink-0 items-center gap-2 py-1.5">
          <DropdownMenu>
            <DropdownMenuTrigger asChild>
              <Button size="sm" variant="secondary" icon={ListFilter} disabled={editing}>
                {mode === "events"
                  ? "Filters: Events"
                  : mode === "workflows"
                    ? "Filters: Workflows"
                    : "Filters"}
              </Button>
            </DropdownMenuTrigger>
            <DropdownMenuContent align="end">
              <MenuItem label="Schedules" onSelect={() => selectMode("schedules")} />
              <MenuItem label="Events" onSelect={() => selectMode("events")} />
              <MenuItem label="Workflows" onSelect={() => selectMode("workflows")} />
              <MenuItem label="Runs" onSelect={() => selectMode("runs")} />
            </DropdownMenuContent>
          </DropdownMenu>
          <div className="w-52 @max-xl/automations:w-28">
            <SearchField
              value={searchQuery}
              onChange={(event) => setSearchQuery(event.target.value)}
              placeholder="Search..."
            />
          </div>
        </div>
      </div>

      {/* Body */}
      <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-6 py-5">
        {error ? (
          <ErrorState
            title="Couldn’t load agent channels"
            action={{ label: "Retry", onClick: () => void reload({ force: true }) }}
          />
        ) : !data ? (
          <PaneLoading label="Loading agent channels" />
        ) : null}
        {mode === "workflows" || (data && !error) ? (
          <HubAutomation
            mode={mode}
            createSignal={createSignal}
            searchQuery={searchQuery}
            onEditingChange={setEditing}
            spaceId={spaceId}
            workspace={workspace}
            channels={error ? [] : channels}
            openThread={(channel, thread) =>
              requestOpenRoute(agentThreadPath(spaceId, channel, thread), true)
            }
          />
        ) : null}
      </div>
    </main>
  );
}
