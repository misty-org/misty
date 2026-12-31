import { SettingsRow, SettingsSection, Switch } from "@misty-ui/desktop";
import type { UnifiedDevice } from "@/features/account";
import { ExtensionsPage } from "./ExtensionsPage";
import { HubColumn } from "./HubColumn";
import type { ExtensionsPartProps } from "./HubExtensions";
import { useDeviceExtensions } from "./useDeviceExtensions";

/** Another computer's skills and MCP servers, and what can be changed there from here. */
export function DeviceExtensions({
  device,
  ...props
}: ExtensionsPartProps & { device: UnifiedDevice }) {
  const hub = useDeviceExtensions(device);
  const servers = hub.items.filter((item) => item.config);
  return (
    <ExtensionsPage
      {...props}
      hub={hub}
      line={hub.line}
      loading={hub.loading}
      readOnly={hub.readOnly}
      servers={
        <HubColumn>
          <SettingsSection title="MCP servers" description={hub.line}>
            {servers.length ? null : (
              <SettingsRow
                label="No MCP servers configured"
                description="Servers added in an engine's config file on that computer also appear here."
              />
            )}
            {servers.map((item) => (
              <SettingsRow
                key={item.id}
                label={item.name}
                description={[item.source, item.description, item.config?.readonly]
                  .filter(Boolean)
                  .join(", ")}
              >
                <Switch
                  aria-label={item.name}
                  checked={item.config?.on ?? false}
                  disabled={
                    hub.readOnly || Boolean(item.config?.readonly) || hub.busyId === item.id
                  }
                  onCheckedChange={(on) => hub.turnServer(item.id, on)}
                />
              </SettingsRow>
            ))}
          </SettingsSection>
        </HubColumn>
      }
    />
  );
}
