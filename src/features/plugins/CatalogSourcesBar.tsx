import { Surface, Switch, Text } from "@misty/ui";
import { setCatalogPreferences, type PluginCatalogPreferences } from "./catalog_preferences";

export function CatalogSourcesBar({
  scope,
  prefs,
  onChanged,
}: {
  scope: string;
  prefs: PluginCatalogPreferences;
  onChanged?: () => void;
}) {
  return (
    <Surface
      tone="card"
      edge="hairline"
      radius="lg"
      className="mx-6 mb-4 flex flex-col gap-3 p-3.5"
    >
      <Text size="caption" weight="semibold" tone="bright">
        Catalog sources
      </Text>
      <div className="flex items-center justify-between gap-3">
        <div className="flex min-w-0 flex-col">
          <Text size="body">Official plugins with panels or workers</Text>
          <Text size="meta" tone="muted" wrap>
            Opt in to sandboxed UI panels and workers from stablyai/orca-plugins (explicit consent
            required).
          </Text>
        </div>
        <Switch
          aria-label="Official plugins with panels or workers"
          checked={prefs.includeOfficialExecutables}
          onCheckedChange={(checked) => {
            setCatalogPreferences(scope, { includeOfficialExecutables: checked });
            onChanged?.();
          }}
        />
      </div>
      <div className="flex items-center justify-between gap-3">
        <div className="flex min-w-0 flex-col">
          <Text size="body">Community catalog (stablyai/orca-community-plugins)</Text>
          <Text size="meta" tone="muted" wrap>
            Opt in to third-party community plugins with SHA-256 pinning and kill-list verification.
          </Text>
        </div>
        <Switch
          aria-label="Community catalog"
          checked={prefs.includeCommunity}
          onCheckedChange={(checked) => {
            setCatalogPreferences(scope, { includeCommunity: checked });
            onChanged?.();
          }}
        />
      </div>
    </Surface>
  );
}
