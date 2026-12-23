import { HatGlasses } from "lucide-react";
import { useState } from "react";
import { EmptyState, ListRow, RowGroupSection, RowGroupStack } from "@misty/ui";
import { pageLabel } from "@/features/browser/webviews/page_label";
import { reopenTab, showTab, useBrowserTabs, type WebTab } from "./browser_tabs";
import { SavedPagesFrame } from "./SavedPagesDialog";
import { SiteMark } from "./SiteMark";
import { shownAddress } from "./web_address";

/** Finds an open tab, or one closed a moment ago. */
export function TabSearchDialog({ onClose }: { onClose(): void }) {
  const tabs = useBrowserTabs((state) => state.tabs);
  const closed = useBrowserTabs((state) => state.closed);
  const active = useBrowserTabs((state) => state.active);
  const [query, setQuery] = useState("");
  const words = query.trim().toLowerCase();
  const name = (tab: WebTab) => tab.name || pageLabel(tab.url, tab.title);
  const matches = (tab: WebTab) =>
    `${name(tab)} ${tab.title} ${tab.url}`.toLowerCase().includes(words);
  const open = tabs.filter(matches).sort((a, b) => b.usedAt - a.usedAt);
  const recent = closed.map(({ tab }, index) => ({ tab, index })).filter(({ tab }) => matches(tab));
  const row = (tab: WebTab, choose: () => void) => (
    <ListRow
      key={tab.id}
      leading={tab.private ? HatGlasses : <SiteMark url={tab.url} icon={tab.icon} />}
      label={name(tab)}
      description={shownAddress(tab.url)}
      selected={tab.id === active}
      onOpen={() => {
        onClose();
        choose();
      }}
    />
  );
  return (
    <SavedPagesFrame title="Tabs" query={query} onQuery={setQuery} onClose={onClose}>
      {open.length || recent.length ? (
        <RowGroupStack>
          {open.length ? (
            <RowGroupSection title="Open">
              {open.map((tab) => row(tab, () => showTab(tab.id)))}
            </RowGroupSection>
          ) : null}
          {recent.length ? (
            <RowGroupSection title="Recently closed">
              {recent.map(({ tab, index }) => row(tab, () => void reopenTab(index)))}
            </RowGroupSection>
          ) : null}
        </RowGroupStack>
      ) : (
        <EmptyState title={words ? "Nothing matches" : "No tabs yet"} />
      )}
    </SavedPagesFrame>
  );
}
