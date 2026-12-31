import { Search, Server } from "lucide-react";
import { useState, type KeyboardEvent } from "react";
import { BrowserSearchPanel } from "@misty-ui/desktop";
import { browserSearchName } from "@/features/browser/browserSearch";
import {
  closeSearch,
  openAddress,
  searchEngine,
  useBrowserSearch,
  type SearchRequest,
} from "./browserActions";
import { showTab, webTab } from "./browserTabs";
import { SiteMark } from "./SiteMark";
import { forgetVisits, useSuggestions, type Suggestion } from "./suggestions";

function Panel({ request }: { request: SearchRequest }) {
  const [typed, setTyped] = useState(() => webTab(request.tab ?? null)?.url ?? "");
  const [edited, setEdited] = useState(false);
  const [cursor, setCursor] = useState(0);
  const [removed, setRemoved] = useState<readonly string[]>([]);
  const engine = browserSearchName(searchEngine());
  const query = typed.trim();
  const asked = edited ? query : "";
  const rows = useSuggestions(asked, engine).filter((row) => !removed.includes(row.id));
  const selected = Math.min(cursor, Math.max(0, rows.length - 1));
  const choose = (row: Suggestion | undefined, inNewTab = false) => {
    const hidden = request.private ?? webTab(request.tab ?? null)?.private;
    const to = inNewTab
      ? { private: hidden }
      : { tab: request.tab, group: request.group, private: hidden };
    if (row?.kind === "tab" && !inNewTab) showTab(row.id.slice("tab:".length));
    else if (row?.kind === "search") openAddress(row.label, to);
    else if (row && row.kind !== "go") openAddress(row.url, to);
    else if (query) openAddress(query, to);
    else return;
    closeSearch();
  };
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.nativeEvent.isComposing) return;
    if ((event.key === "ArrowDown" || event.key === "ArrowUp") && rows.length) {
      event.preventDefault();
      setCursor((selected + (event.key === "ArrowDown" ? 1 : -1) + rows.length) % rows.length);
    } else if (event.key === "Enter") {
      event.preventDefault();
      choose(asked || cursor > 0 ? rows[selected] : undefined, event.metaKey || event.ctrlKey);
    }
  };
  return (
    <BrowserSearchPanel
      open
      anchor={request.anchor}
      engine={engine}
      value={typed}
      onChange={(value) => {
        setTyped(value);
        setEdited(true);
        setCursor(0);
      }}
      onKeyDown={onKeyDown}
      rows={rows.map((row) => ({
        id: row.id,
        label: row.label,
        icon:
          row.kind === "go" || row.kind === "search" ? (
            <Search />
          ) : row.kind === "local" ? (
            <Server />
          ) : (
            <SiteMark url={row.url} icon={row.icon} />
          ),
        removable: row.removable,
      }))}
      selected={selected}
      onSelect={setCursor}
      onChoose={(id) => choose(rows.find((row) => row.id === id))}
      onRemove={(id) => {
        const row = rows.find((item) => item.id === id);
        if (!row) return;
        setRemoved([...removed, id]);
        void forgetVisits(row.url).catch(() => undefined);
      }}
      onClose={closeSearch}
    />
  );
}

/** The search panel, open while something asks for an address. */
export function BrowserSearch() {
  const request = useBrowserSearch((state) => state.request);
  return request ? <Panel request={request} /> : null;
}
