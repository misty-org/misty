import { Badge, Button, Notice, RowGroup, SectionHeading, Text } from "@misty-ui/mobile";
import { hostTransport } from "@misty/agent-kit/host/hostRequests";
import { Globe, RefreshCw, Smartphone } from "lucide-react-native";
import { useCallback, useEffect, useState } from "react";
import { Image, Linking, View } from "react-native";
import { RemoteBrowserTabsSheet, type MobileRemoteBrowserTab } from "@/features/hub/RemoteBrowserTabsSheet";
import { reasonOf } from "@/state/reason";

interface RemoteSimulatorInfo {
  id: string;
  name: string;
  platform: string;
  state: string;
  screenshot_base64?: string;
}

/** Shows the paired computer's open browser tabs and booted simulators for this thread. */
export function ThreadMediaPanel({
  computerId,
  computerName,
  online,
}: {
  computerId?: string;
  computerName?: string;
  online: boolean;
}) {
  const [tabs, setTabs] = useState<MobileRemoteBrowserTab[]>([]);
  const [simulators, setSimulators] = useState<RemoteSimulatorInfo[]>([]);
  const [loading, setLoading] = useState(false);
  const [error, setError] = useState<string>();
  const [tabsSheetOpen, setTabsSheetOpen] = useState(false);

  const refresh = useCallback(async () => {
    if (!computerId || !online) return;
    setLoading(true);
    setError(undefined);
    try {
      const [browserRes, simRes] = await Promise.allSettled([
        hostTransport().request<{ tabs?: Array<{ id: string; title: string; url: string }> }>(
          computerId,
          "host.browsers.list",
          {},
        ),
        hostTransport().request<{ simulators?: RemoteSimulatorInfo[] }>(
          computerId,
          "host.simulators.list",
          {},
        ),
      ]);
      if (browserRes.status === "fulfilled" && Array.isArray(browserRes.value?.tabs)) {
        setTabs(
          browserRes.value.tabs.map((t) => ({
            tabId: t.id,
            deviceId: computerId,
            deviceName: computerName ?? "Computer",
            title: t.title || t.url,
            url: t.url,
          })),
        );
      }
      if (simRes.status === "fulfilled" && Array.isArray(simRes.value?.simulators)) {
        setSimulators(simRes.value.simulators);
      }
    } catch (reason) {
      setError(reasonOf(reason));
    } finally {
      setLoading(false);
    }
  }, [computerId, computerName, online]);

  useEffect(() => {
    if (online && computerId) void refresh();
  }, [computerId, online, refresh]);

  if (!computerId) return null;

  return (
    <View className="gap-2">
      <View className="flex-row items-center justify-between pr-3">
        <SectionHeading title="Browser & Simulators" />
        {online ? (
          <Button
            size="sm"
            icon={RefreshCw}
            label="Refresh"
            busy={loading}
            onPress={() => void refresh()}
          />
        ) : null}
      </View>
      {error ? <Notice tone="error" message={error} className="mx-3" /> : null}
      {!online ? (
        <Text size="meta" tone="muted" className="px-4">
          {computerName ?? "This computer"} is offline. Browser tabs and simulators appear here when
          it is online.
        </Text>
      ) : (
        <RowGroup>
          <View className="gap-2 px-3.5 py-3">
            <View className="flex-row items-center justify-between">
              <View className="flex-row items-center gap-2">
                <Globe size={16} color="#9ba1a6" />
                <Text weight="medium">Browser tabs ({tabs.length})</Text>
              </View>
              {tabs.length > 0 ? (
                <Button size="sm" label="View all" onPress={() => setTabsSheetOpen(true)} />
              ) : null}
            </View>
            {tabs.length === 0 ? (
              <Text size="caption" tone="muted">
                No open non-private browser tabs on {computerName ?? "this computer"}.
              </Text>
            ) : (
              tabs.slice(0, 3).map((tab) => (
                <View key={tab.tabId} className="flex-row items-center justify-between gap-2">
                  <Text size="caption" oneLine className="min-w-0 flex-1">
                    {tab.title}
                  </Text>
                  {/^https?:\/\//i.test(tab.url) ? (
                    <Button
                      size="sm"
                      label="Open"
                      onPress={() => void Linking.openURL(tab.url).catch(() => undefined)}
                    />
                  ) : null}
                </View>
              ))
            )}
          </View>

          <View className="gap-2 border-t border-charcoal-border px-3.5 py-3">
            <View className="flex-row items-center gap-2">
              <Smartphone size={16} color="#9ba1a6" />
              <Text weight="medium">Simulators ({simulators.length})</Text>
            </View>
            {simulators.length === 0 ? (
              <Text size="caption" tone="muted">
                No booted iOS or Android simulators detected on {computerName ?? "this computer"}.
              </Text>
            ) : (
              simulators.map((sim) => (
                <View key={sim.id} className="gap-1.5 rounded-lg bg-row-hover p-2.5">
                  <View className="flex-row items-center justify-between gap-2">
                    <Text size="caption" weight="medium" oneLine className="min-w-0 flex-1">
                      {sim.name}
                    </Text>
                    <Badge label={`${sim.platform} · ${sim.state}`} />
                  </View>
                  {sim.screenshot_base64 ? (
                    <Image
                      accessibilityLabel={sim.name}
                      source={{ uri: `data:image/png;base64,${sim.screenshot_base64}` }}
                      className="h-44 w-full rounded-md bg-charcoal-bg"
                      resizeMode="contain"
                    />
                  ) : null}
                </View>
              ))
            )}
          </View>
        </RowGroup>
      )}
      <RemoteBrowserTabsSheet
        visible={tabsSheetOpen}
        tabs={tabs}
        onClose={() => setTabsSheetOpen(false)}
      />
    </View>
  );
}
