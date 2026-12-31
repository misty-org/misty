import { PaneLoading } from "@misty-ui/desktop";
import { DesktopSettingsRow as Row } from "@/features/settings/components/DesktopSettingsUI";
import { definitionById, fromLegacy } from "@/features/settings/device-preferences/registry";
import { useDevicePreferences } from "@/features/settings/device-preferences/store";
import { ChoiceControl, SwitchControl, TextControl } from "@/features/settings/SettingsControls";
import { useSettingsStore } from "@/features/settings/preferences/useSettingsStore";

export function PreferenceRow({ id, description }: { id: string; description?: string }) {
  const d = definitionById.get(id)!;
  const store = useSettingsStore();
  const ready = useDevicePreferences((s) => s.ready);
  if (!store.settings)
    return (
      <Row label={d.label} description={description}>
        <PaneLoading label={d.label} row />
      </Row>
    );
  const section = store.settings.document[d.section] as Record<string, unknown> | undefined;
  const value = fromLegacy(d, section?.[d.key]);
  const update = (next: string | number | boolean) => store.updateSetting(d.section, d.key, next);
  return (
    <Row label={d.label} description={description}>
      {d.type === "boolean" ? (
        <SwitchControl
          checked={Boolean(value)}
          disabled={store.working || !ready}
          onChange={update}
        />
      ) : d.enum ? (
        <ChoiceControl
          disabled={store.working || !ready}
          value={String(value)}
          onValueChange={update}
          options={d.enum.map((v) => ({ value: v, label: v || "Model default" }))}
        />
      ) : (
        <TextControl value={String(value)} disabled={store.working || !ready} onCommit={update} />
      )}
    </Row>
  );
}
