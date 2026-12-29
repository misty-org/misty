import { useAppStore } from "@/shell";
import { Button, ErrorState, PaneLoading, RowGroupStack, SearchField } from "@misty/ui";
import { memo, Suspense, useEffect, useMemo, useState } from "react";
import { useNavigate } from "react-router-dom";
import { hubSectionRoute, isHubSection } from "@/shared/lib/hub_route";
import { useShallow } from "zustand/react/shallow";
import {
  DesktopSettingsFrame,
  DesktopSettingsNotice,
  DesktopSettingsSection,
  TitledSettingsSection,
} from "./components/DesktopSettingsUI";
import { SettingsSaveBar } from "./components/SettingsSaveBar";
import type { DesktopSettingsNavEntry } from "./components/SettingsNavigation";
import {
  searchSettings,
  SettingsSearchResults,
  type SettingsSearchResult,
} from "./components/SettingsSearchResults";
import { SettingsPageScope } from "./device-preferences/SettingScope";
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
import type { SettingsContentProps, SettingsSection } from "./settings_types";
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
      launchOnLogin: state.launchOnLogin,
      shortcuts: state.shortcuts,
      working: state.working,
      error: state.error,
      setActiveSection: state.setActiveSection,
      updateSetting: state.updateSetting,
      load: state.load,
      updateShortcut: state.updateShortcut,
      reassignShortcut: state.reassignShortcut,
      resetShortcuts: state.resetShortcuts,
    })),
  );
  const navigate = useNavigate();
  const app = useAppStore((state) => state.app);
  const preferences = useDevicePreferences(
    useShallow((state) => ({ ready: state.ready, error: state.error, refresh: state.refresh })),
  );
  const [query, setQuery] = useState("");
  const section = store.activeSection;
  const entry = settingsPage(section) ?? settingsRegistry[0];
  const focusTarget = store.focusTarget;
  const focus = useMemo(
    () =>
      focusTarget.label === `page:${section}` && entry.id !== section
        ? { ...focusTarget, label: `page:${entry.id}` }
        : focusTarget,
    [focusTarget, section, entry.id],
  );
  const content = useFocusSettingRow(focus);
  const { settings, load } = store;
  const pageEntries = useMemo(
    () => settingsRegistry.filter((item) => item.area === entry.area),
    [entry.area],
  );
  const results = useMemo(() => searchSettings(query), [query]);

  useEffect(() => {
    if (!settings) void load();
  }, [settings, load]);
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
    if (!isHubSection(result.page)) return select(result.page, result.focus);
    if (blockIfUnsaved()) return;
    onClose?.();
    navigate(hubSectionRoute(result.page));
  };
  const settingsDocument = settings?.document;
  const working = store.working || !preferences.ready;
  const {
    launchOnLogin,
    updateSetting,
    updateShortcut,
    reassignShortcut,
    resetShortcuts,
    shortcuts,
    error: loadError,
  } = store;
  const controls = useMemo<SettingsContentProps>(
    () => ({
      document: settingsDocument ?? {},
      launchOnLogin,
      working,
      onSettingChange: updateSetting,
      onLoad: load,
      onOpenResource: (path) => {
        if (blockIfUnsaved()) return;
        onClose?.();
        navigate(path);
      },
      onShortcutChange: updateShortcut,
      onShortcutReassign: reassignShortcut,
      onResetShortcuts: resetShortcuts,
      shortcuts,
      app,
    }),
    [
      settingsDocument,
      launchOnLogin,
      working,
      updateSetting,
      load,
      onClose,
      navigate,
      updateShortcut,
      reassignShortcut,
      resetShortcuts,
      shortcuts,
      app,
    ],
  );
  const pageTitle = settingsAreas[entry.area].label;
  const error = (settings ? store.error : null) || preferences.error;
  const page = useMemo(() => {
    const loading = (
      <DesktopSettingsSection title={pageTitle} section="loading">
        <PaneLoading label={pageTitle} inline />
      </DesktopSettingsSection>
    );
    return (
      <RowGroupStack ref={content}>
        {settings ? null : loadError ? (
          <ErrorState
            inline
            title="Settings couldn't load"
            line="Something went wrong on this device. Try again in a moment."
            action={{ label: "Try again", onClick: () => void load() }}
          />
        ) : (
          loading
        )}
        {settings && (
          <Suspense fallback={loading}>
            {pageEntries.map((item) => {
              const Block = item.Component;
              const body = (
                <SettingsPageScope.Provider value={{ page: item.id, owner: item.owner }}>
                  <Block {...controls} />
                </SettingsPageScope.Provider>
              );
              const marks = {
                "data-settings-page": item.id,
                "data-settings-area": item.area,
                "data-settings-target": `page:${item.id}`,
                tabIndex: -1,
              };
              return item.title ? (
                <TitledSettingsSection
                  key={item.id}
                  title={item.title}
                  section={item.id}
                  {...marks}
                >
                  {body}
                </TitledSettingsSection>
              ) : (
                <RowGroupStack key={item.id} {...marks} className="outline-none">
                  {body}
                </RowGroupStack>
              );
            })}
          </Suspense>
        )}
      </RowGroupStack>
    );
  }, [content, settings, loadError, load, pageTitle, pageEntries, controls]);

  return (
    <DesktopSettingsFrame
      activeId={pageEntries[0].id}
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
      {page}
    </DesktopSettingsFrame>
  );
});

export default SettingsWorkspace;
