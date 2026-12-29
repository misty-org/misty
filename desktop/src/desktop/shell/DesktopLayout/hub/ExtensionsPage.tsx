import { useMemo, useState, type ReactNode } from "react";
import { GitBranch, Plus, RefreshCw } from "lucide-react";
import {
  ChoiceGroup,
  EmptyState,
  ErrorState,
  FramedBar,
  IconButton,
  PaneLoading,
  SearchField,
  Separator,
  Text,
} from "@misty/ui";
import { ExtensionDetailDialog } from "./ExtensionDetailDialog";
import { ExtensionReposDialog } from "./ExtensionReposDialog";
import { ExtensionRow } from "./ExtensionRow";
import { visibleExtensions, type ExtensionHub, type HubTab } from "./extension_items";
import { extensionViews, type ExtensionView } from "./hub_parts";

/** The skills and MCP servers of one computer. */
export function ExtensionsPage({
  hub,
  view,
  onView,
  line,
  loading = false,
  readOnly = false,
  servers,
}: {
  hub: ExtensionHub;
  view: ExtensionView;
  onView(view: ExtensionView): void;
  /** Why another computer can't be asked now. */
  line?: string;
  /** Nothing is known of that computer yet. */
  loading?: boolean;
  readOnly?: boolean;
  /** The list of the MCP servers the agents' own files set up. */
  servers: ReactNode;
}) {
  const [query, setQuery] = useState("");
  const [reposOpen, setReposOpen] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const listed = view !== "servers";
  const selected = selectedId ? hub.items.find((item) => item.id === selectedId) : undefined;
  return (
    <>
      <FramedBar
        size="tools"
        aria-label="Extensions"
        start={
          <ChoiceGroup<ExtensionView>
            label="Extension views"
            track="bare"
            value={view}
            onChange={onView}
            options={extensionViews}
          />
        }
      >
        {listed ? (
          <>
            <SearchField
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              placeholder="Search"
              containerClassName="w-36 sm:w-48"
            />
            <IconButton
              label="Add GitHub repo"
              disabled={readOnly}
              onClick={() => setReposOpen(true)}
            >
              <Plus />
            </IconButton>
            <IconButton
              label="Extension repos"
              disabled={readOnly}
              onClick={() => setReposOpen(true)}
            >
              <GitBranch />
            </IconButton>
          </>
        ) : null}
        <IconButton label="Refresh" onClick={() => void hub.refresh()}>
          <RefreshCw />
        </IconButton>
      </FramedBar>
      <Separator />
      {loading ? (
        <PaneLoading label="Extensions" />
      ) : line && !hub.items.length ? (
        <ErrorState
          title="Extensions couldn't load"
          line={line}
          action={{ label: "Try again", icon: RefreshCw, onClick: () => void hub.refresh() }}
        />
      ) : listed ? (
        <div className="misty-scrollbar-stable min-h-0 flex-1 overflow-y-auto px-(--ui-page-inset) pt-3 pb-6">
          {line ? (
            <Text as="p" size="meta" tone="muted" wrap className="px-(--ui-row-inset) pb-2">
              {line}
            </Text>
          ) : null}
          <Rows hub={hub} tab={view} query={query} readOnly={readOnly} onOpen={setSelectedId} />
        </div>
      ) : (
        servers
      )}

      {reposOpen && !readOnly ? (
        <ExtensionReposDialog hub={hub} onClose={() => setReposOpen(false)} />
      ) : null}

      {selected ? (
        <ExtensionDetailDialog
          item={selected}
          bots={hub.bots}
          busy={hub.busyId === selected.id}
          readOnly={readOnly}
          onClose={() => setSelectedId(null)}
          onToggleEngine={(engineId, enabled) => hub.toggleEngine(selected.id, engineId, enabled)}
          onToggleBot={(botId, enabled) => hub.toggleBot(selected.id, botId, enabled)}
        />
      ) : null}
    </>
  );
}

function Rows({
  hub,
  tab,
  query,
  readOnly,
  onOpen,
}: {
  hub: ExtensionHub;
  tab: HubTab;
  query: string;
  readOnly: boolean;
  onOpen(id: string): void;
}) {
  const visible = useMemo(() => visibleExtensions(hub.items, tab, query), [hub.items, tab, query]);
  if (!visible.length) return <HubEmpty tab={tab} />;
  return (
    <div className="flex flex-col gap-0.5">
      {visible.map((item) => (
        <ExtensionRow
          key={item.id}
          item={item}
          busy={hub.busyId === item.id}
          readOnly={readOnly}
          onOpen={() => onOpen(item.id)}
        />
      ))}
    </div>
  );
}

function HubEmpty({ tab }: { tab: HubTab }) {
  if (tab === "updates") {
    return (
      <EmptyState
        title="Everything is up to date"
        line="All connected MCP servers and extension repos are current."
      />
    );
  }
  return (
    <EmptyState
      title={tab === "available" ? "No matching extensions" : "No extensions installed"}
      line="Add a GitHub repo with + or try clearing your search."
    />
  );
}
