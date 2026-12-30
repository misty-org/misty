import { Button, RowGroupStack, SearchField } from "@misty/ui";
import { memo, useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { isDeviceSection, openDevicesDialog } from "@/shared/lib/devices_dialog";
import { hubSectionRoute, isHubSection } from "@/shared/lib/hub_route";
import { openServerDialog } from "@/shared/lib/server_dialog";
import { useShallow } from "zustand/react/shallow";
import { DesktopSettingsFrame, DesktopSettingsNotice } from "./components/DesktopSettingsUI";
import { SettingsSaveBar } from "./components/SettingsSaveBar";
import type { DesktopSettingsNavEntry } from "./components/SettingsNavigation";
import {
  searchSettings,
  SettingsSearchResults,
  type SettingsSearchResult,
} from "./components/SettingsSearchResults";
import {
  blockIfUnsaved,
  setSettingsStaging,
  useDevicePreferences,
} from "./device-preferences/store";
import { settingsErrorMessage } from "./settings_errors";
import {
  settingsAreaEntry,
  settingsAreas,
  settingsAreaOrder,
  settingsPage,
  settingsRegistry,
} from "./SettingsRegistry";
import { SettingsBlocks, useSettingsControls } from "./SettingsBlocks";
import type { SettingsSection } from "./settings_types";
import { useSettingsStore } from "./preferences/use_settings_store";
import { useFocusSettingRow } from "./use_focus_setting_row";

const navItems = (): DesktopSettingsNavEntry<SettingsSection>[] =>
  settingsAreaOrder.flatMap((area) => {
    const first = settingsAreaEntry(area);
    return first
      ? [
          {
            id: first.id,
            label: settingsAreas[area].label,
            icon: settingsAreas[area].icon,
            group: settingsAreas[area].group,
          },
        ]
      : [];
  });

interface SettingsWorkspaceProps {
  presentation?: "page" | "overlay";
  onClose?: () => void;
}

export const SettingsWorkspace = memo(function SettingsWorkspace(props: SettingsWorkspaceProps) {
  const store = useSettingsStore(
    useShallow((state) => ({
      activeSection: state.activeSection,
      focusTarget: state.focusTarget,
      settings: state.settings,
      error: state.error,
      setActiveSection: state.setActiveSection,
      load: state.load,
    })),
  );
  const navigate = useNavigate();
  const preferences = useDevicePreferences(
    useShallow((state) => ({ ready: state.ready, error: state.error, refresh: state.refresh })),
  );
  const [query, setQuery] = useState("");
  const section = store.activeSection;
  const found = settingsPage(section);
  const entry = found && settingsAreaOrder.includes(found.area) ? found : settingsRegistry[0];
  const focusTarget = store.focusTarget;
  const focus = useMemo(
    () =>
      focusTarget.label === `page:${section}` && entry.id !== section
        ? { ...focusTarget, label: `page:${entry.id}` }
        : focusTarget,
    [focusTarget, section, entry.id],
  );
  const content = useFocusSettingRow(focus);
  const { settings } = store;
  const results = useMemo(() => searchSettings(query), [query]);

  useEffect(() => {
    setSettingsStaging(true);
    return () => setSettingsStaging(false);
  }, []);

  const select = (id: SettingsSection, focus?: string) => {
    store.setActiveSection(id, focus);
    setQuery("");
  };
  const { onClose } = props;
  const openResult = (result: SettingsSearchResult) => {
    if (result.page === "server") {
      if (blockIfUnsaved()) return;
      onClose?.();
      openServerDialog();
      return;
    }
    if (isDeviceSection(result.page)) {
      if (blockIfUnsaved()) return;
      onClose?.();
      openDevicesDialog(result.page);
      return;
    }
    if (!isHubSection(result.page)) return select(result.page, result.focus);
    if (blockIfUnsaved()) return;
    onClose?.();
    navigate(hubSectionRoute(result.page, result.focus || undefined));
  };
  const controls = useSettingsControls((path) => {
    onClose?.();
    navigate(path);
  });
  const pageTitle = settingsAreas[entry.area].label;
  const error = (settings ? store.error : null) || preferences.error;
  return (
    <DesktopSettingsFrame
      activeId={settingsAreaEntry(entry.area)?.id ?? entry.id}
      ariaLabel="Settings"
      items={navItems()}
      navigationLabel="Settings sections"
      onClose={() => {
        if (!blockIfUnsaved()) props.onClose?.();
      }}
      saveBar={<SettingsSaveBar />}
      onSelect={(id) => select(id)}
      presentation={props.presentation}
      title={pageTitle}
      navigationHeader={
        <SearchField
          findScope="settings"
          aria-label="Search settings"
          placeholder="Search"
          value={query}
          onChange={(event) => setQuery(event.target.value)}
          onClear={() => setQuery("")}
          onKeyDown={(event) => {
            if (event.key === "Enter" && results[0]) openResult(results[0]);
          }}
        />
      }
      navigationOverride={
        query.trim() ? (
          <SettingsSearchResults query={query} results={results} onSelect={openResult} />
        ) : undefined
      }
      contentHeader={
        error ? (
          <DesktopSettingsNotice
            action={
              <Button
                variant="quiet"
                onClick={() =>
                  void (preferences.ready ? preferences.refresh() : store.load()).catch(() => {})
                }
              >
                Retry
              </Button>
            }
          >
            {settingsErrorMessage(error)}
          </DesktopSettingsNotice>
        ) : null
      }
    >
      <RowGroupStack ref={content}>
        <SettingsBlocks area={entry.area} controls={controls} />
      </RowGroupStack>
    </DesktopSettingsFrame>
  );
});

export default SettingsWorkspace;
