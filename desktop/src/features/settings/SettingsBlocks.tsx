import { Suspense, useEffect, useMemo, useRef } from "react";
import { useShallow } from "zustand/react/shallow";
import { ErrorState, PaneLoading, RowGroupStack } from "@misty-ui/desktop";
import { useAppStore } from "@app/shell";
import { DesktopSettingsSection, TitledSettingsSection } from "./components/DesktopSettingsUI";
import { SettingsPageScope } from "./device-preferences/SettingScope";
import { blockIfUnsaved, useDevicePreferences } from "./device-preferences/store";
import { useSettingsStore } from "./preferences/useSettingsStore";
import { settingsAreas, settingsRegistry, type SettingsArea } from "./SettingsRegistry";
import type { SettingsContentProps } from "./settingsTypes";

/** What every block of settings reads and changes. `onOpen` leaves for another page. */
export function useSettingsControls(onOpen: (path: string) => void): SettingsContentProps {
  const store = useSettingsStore(
    useShallow((state) => ({
      document: state.settings?.document,
      loaded: state.settings !== null,
      launchOnLogin: state.launchOnLogin,
      shortcuts: state.shortcuts,
      working: state.working,
      load: state.load,
      updateSetting: state.updateSetting,
      updateShortcut: state.updateShortcut,
      reassignShortcut: state.reassignShortcut,
      resetShortcuts: state.resetShortcuts,
    })),
  );
  const app = useAppStore((state) => state.app);
  const ready = useDevicePreferences((state) => state.ready);
  const { loaded, load } = store;
  useEffect(() => {
    if (!loaded) void load();
  }, [loaded, load]);
  const open = useRef(onOpen);
  useEffect(() => {
    open.current = onOpen;
  });
  return useMemo<SettingsContentProps>(
    () => ({
      document: store.document ?? {},
      launchOnLogin: store.launchOnLogin,
      working: store.working || !ready,
      onSettingChange: store.updateSetting,
      onLoad: store.load,
      onOpenResource: (path) => {
        if (!blockIfUnsaved()) open.current(path);
      },
      onShortcutChange: store.updateShortcut,
      onShortcutReassign: store.reassignShortcut,
      onResetShortcuts: store.resetShortcuts,
      shortcuts: store.shortcuts,
      app,
    }),
    [store, ready, app],
  );
}

/** The blocks of one page of Settings, or of one part of the Hub. */
export function SettingsBlocks({
  area,
  controls,
}: {
  area: SettingsArea;
  controls: SettingsContentProps;
}) {
  const loaded = useSettingsStore((state) => state.settings !== null);
  const error = useSettingsStore((state) => state.error);
  const load = useSettingsStore((state) => state.load);
  const { label } = settingsAreas[area];
  const loading = (
    <DesktopSettingsSection title={label} section="loading">
      <PaneLoading label={label} inline />
    </DesktopSettingsSection>
  );
  if (!loaded)
    return error ? (
      <ErrorState
        inline
        title="Settings couldn't load"
        line="Something went wrong on this device. Try again in a moment."
        action={{ label: "Try again", onClick: () => void load() }}
      />
    ) : (
      loading
    );
  return (
    <Suspense fallback={loading}>
      {settingsRegistry
        .filter((item) => item.area === area)
        .map((item) => {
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
            <TitledSettingsSection key={item.id} title={item.title} section={item.id} {...marks}>
              {body}
            </TitledSettingsSection>
          ) : (
            <RowGroupStack key={item.id} {...marks} className="outline-none">
              {body}
            </RowGroupStack>
          );
        })}
    </Suspense>
  );
}
