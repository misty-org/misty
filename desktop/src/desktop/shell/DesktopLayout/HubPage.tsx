import { useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { GitBranch, Plus, RefreshCw } from "lucide-react";
import {
  ChoiceGroup,
  EmptyState,
  FramedBar,
  FramedPage,
  IconButton,
  SearchField,
  Text,
} from "@misty/ui";
import { globalPagePath } from "./shell_modes";
import { ExtensionDetailDialog } from "./hub/ExtensionDetailDialog";
import { ExtensionReposDialog } from "./hub/ExtensionReposDialog";
import { ExtensionRow } from "./hub/ExtensionRow";
import { visibleExtensions, type HubTab } from "./hub/extension_items";
import { useExtensionHub } from "./hub/use_extension_hub";

const HUB_TABS: readonly { value: HubTab; label: string }[] = [
  { value: "installed", label: "Installed" },
  { value: "available", label: "Available" },
  { value: "updates", label: "Updates" },
  { value: "all", label: "All" },
];

function hubTab(route: string): HubTab {
  const tab = new URLSearchParams(route.split("?")[1]?.split("#")[0] ?? "").get("tab");
  if (tab === "available" || tab === "updates" || tab === "all") return tab;
  if (tab === "mcp") return "available";
  return "installed";
}

export function HubPage({ scope: _scope, route }: { scope: string; route: string }) {
  const navigate = useNavigate();
  const tab = hubTab(route);
  const [query, setQuery] = useState("");
  const [reposOpen, setReposOpen] = useState(false);
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const hub = useExtensionHub();
  const visible = useMemo(() => visibleExtensions(hub.items, tab, query), [hub.items, tab, query]);
  const selected = selectedId ? hub.items.find((item) => item.id === selectedId) : undefined;

  return (
    <FramedPage
      toolbar={
        <FramedBar
          aria-label="Extensions navigation"
          start={
            <div className="flex items-center gap-3">
              <Text size="meta" weight="medium" className="hidden sm:inline">
                Extensions
              </Text>
              <ChoiceGroup<HubTab>
                label="Extension views"
                track="bare"
                value={tab}
                onChange={(next) =>
                  navigate(`${globalPagePath("hub")}?tab=${next}`, { replace: true })
                }
                options={HUB_TABS}
              />
            </div>
          }
        >
          <div className="flex items-center gap-1">
            <SearchField
              value={query}
              onChange={(event) => setQuery(event.target.value)}
              onClear={() => setQuery("")}
              placeholder="Search"
              containerClassName="w-36 sm:w-48"
            />
            <IconButton label="Add GitHub repo" onClick={() => setReposOpen(true)}>
              <Plus />
            </IconButton>
            <IconButton label="Extension repos" onClick={() => setReposOpen(true)}>
              <GitBranch />
            </IconButton>
            <IconButton label="Refresh" onClick={() => void hub.refresh()}>
              <RefreshCw />
            </IconButton>
          </div>
        </FramedBar>
      }
    >
      <div className="misty-scrollbar-stable h-full min-h-0 overflow-y-auto px-4 py-2 sm:px-6">
        {visible.length === 0 ? (
          <HubEmpty tab={tab} />
        ) : (
          <div className="flex flex-col">
            {visible.map((item) => (
              <ExtensionRow
                key={item.id}
                item={item}
                busy={hub.busyId === item.id}
                onOpen={() => setSelectedId(item.id)}
              />
            ))}
          </div>
        )}
      </div>

      {reposOpen ? (
        <ExtensionReposDialog
          repos={hub.repos}
          onClose={() => setReposOpen(false)}
          onSaveRepo={hub.saveRepo}
          onRemoveRepo={hub.removeRepo}
        />
      ) : null}

      {selected ? (
        <ExtensionDetailDialog
          item={selected}
          bots={hub.bots}
          busy={hub.busyId === selected.id}
          onClose={() => setSelectedId(null)}
          onToggleEngine={(engineId, enabled) => hub.toggleEngine(selected.id, engineId, enabled)}
          onToggleBot={(botId, enabled) => hub.toggleBot(selected.id, botId, enabled)}
        />
      ) : null}
    </FramedPage>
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
