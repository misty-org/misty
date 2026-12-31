import { browserAvailable } from "@/shared/platform/os";
import { isDeviceSection, type DeviceSection } from "@/shared/lib/devicesDialog";
import { isHubSection, type HubSection } from "@/shared/lib/hubRoute";
import { hubCatalog } from "./hubCatalog";
import { settingsCatalog } from "./settingsCatalog";
import { Pressable, Surface, Text } from "@misty-ui/desktop";
import { settingSearchEntries } from "@/features/settings/device-preferences/registry";
import {
  settingsAreaEntry,
  settingsAreas,
  settingsAreaOrder,
  settingsPage,
  settingsPageTitle,
} from "@/features/settings/SettingsRegistry";
import { preferencesWithoutRows } from "@/features/settings/settingsRouting";
import type { SettingsSection } from "@/features/settings/settingsTypes";

export interface SettingsSearchResult {
  key: string;
  label: string;
  page: SettingsSection | HubSection | DeviceSection | "server";
  focus: string;
}

/** Where a result opens, by the name a person knows it by. */
const placeOf = (page: SettingsSearchResult["page"]) => {
  if (page === "server") return "Server";
  if (isDeviceSection(page)) return "Devices";
  if (isHubSection(page)) return "Hub";
  const entry = settingsPage(page);
  return entry ? settingsPageTitle(entry) : "";
};

export function searchSettings(query: string): SettingsSearchResult[] {
  const needle = query.trim().toLowerCase();
  if (!needle) return [];
  const rows = settingSearchEntries
    .filter((d) => !preferencesWithoutRows.has(d.id) && settingsPage(d.page as SettingsSection))
    .filter((d) =>
      `${d.label} ${d.id} ${d.page} ${d.keywords?.join(" ") ?? ""}`.toLowerCase().includes(needle),
    )
    .map((d) => ({
      key: d.id,
      label: d.label,
      page: d.page as SettingsSection,
      focus: d.label,
    }));
  const catalog = settingsCatalog
    .filter((item) => settingsPage(item.page))
    .filter((item) => item.key !== "security.browser_data" || browserAvailable())
    .filter((item) =>
      `${item.label} ${item.page} ${item.keywords.join(" ")}`.toLowerCase().includes(needle),
    )
    .map(({ key, label, page, focus }) => ({ key, label, page, focus }));
  const pages = settingsAreaOrder
    .filter((area) => settingsAreas[area].label.toLowerCase().includes(needle))
    .flatMap((area) => {
      const entry = settingsAreaEntry(area);
      return entry
        ? [{ key: `page:${entry.id}`, label: settingsAreas[area].label, page: entry.id, focus: "" }]
        : [];
    });
  const inHub = hubCatalog
    .filter((item) => `${item.label} ${item.keywords.join(" ")}`.toLowerCase().includes(needle))
    .map(({ key, label, section }) => ({ key, label, page: section, focus: "" }));
  return [...pages, ...rows, ...catalog, ...inHub];
}

function Highlighted({ text, query }: { text: string; query: string }) {
  const at = text.toLowerCase().indexOf(query.trim().toLowerCase());
  if (at < 0 || !query.trim()) return <>{text}</>;
  const end = at + query.trim().length;
  return (
    <>
      {text.slice(0, at)}
      <Surface as="mark" tone="active" className="rounded-sm">
        <Text bare tone="bright">
          {text.slice(at, end)}
        </Text>
      </Surface>
      {text.slice(end)}
    </>
  );
}

export function SettingsSearchResults(props: {
  query: string;
  results: SettingsSearchResult[];
  onSelect: (result: SettingsSearchResult) => void;
}) {
  return (
    <div
      aria-label="Settings search results"
      className="misty-scrollbar grid min-h-0 flex-1 content-start gap-1 overflow-y-auto px-3 [scrollbar-gutter:stable]"
    >
      {props.results.map((result) => {
        const place = placeOf(result.page);
        return (
          <Pressable
            key={result.key}
            wash="control"
            className="grid gap-0.5 rounded-md px-2.5 py-1.5 text-left"
            onClick={() => props.onSelect(result)}
          >
            <Text size="control" tone="default" full={result.label}>
              <Highlighted text={result.label} query={props.query} />
            </Text>
            {result.focus || result.label !== place ? (
              <Text size="meta" tone="muted">
                {place}
              </Text>
            ) : null}
          </Pressable>
        );
      })}
      {!props.results.length ? (
        <Text as="p" size="meta" tone="muted" className="px-2.5 py-1.5">
          No settings match “{props.query.trim()}”
        </Text>
      ) : null}
    </div>
  );
}
