import { useEffect, useState } from "react";
import { Plug } from "lucide-react";
import { EmptyState, OptionSelect } from "@misty/ui";
import { openRouteEvent } from "@/shared/lib/open_route";
import { setToolkitExtraHost } from "@/features/agents";
import { usePluginPanels } from "@/features/plugins/plugin_surfaces";
import { PluginPanelHost } from "@/features/plugins/PluginPanelHost";
import { globalPagePath } from "./shell_modes";

function navigateRoute(route: string) {
  window.dispatchEvent(new CustomEvent(openRouteEvent, { detail: { route } }));
}

export function RightSidebarPluginsPanel() {
  const panels = usePluginPanels();
  const [selectedKey, setSelectedKey] = useState<string>("");
  const active = panels.find((item) => item.panelKey === selectedKey) ?? panels[0];

  if (!active) {
    return (
      <div className="flex min-h-0 flex-1 flex-col p-3">
        <EmptyState
          icon={Plug}
          title="Plugin Panels"
          line="Installed Misty, Orca, and Herdr plugin panels appear here."
          action={{
            label: "Manage plugins",
            onClick: () => navigateRoute(globalPagePath("plugins")),
          }}
        />
      </div>
    );
  }

  return (
    <div className="flex min-h-0 flex-1 flex-col gap-2 p-2">
      {panels.length > 1 && (
        <OptionSelect
          aria-label="Select plugin panel"
          value={active.panelKey}
          options={panels.map((p) => ({ value: p.panelKey, label: p.title }))}
          onValueChange={setSelectedKey}
        />
      )}
      <div className="flex min-h-0 flex-1 flex-col overflow-hidden">
        <PluginPanelHost panel={active} />
      </div>
    </div>
  );
}

export function useDesktopToolkitHost(): void {
  const pluginPanels = usePluginPanels();
  const hasPluginPanels = pluginPanels.length > 0;

  useEffect(() => {
    setToolkitExtraHost({
      hasPluginPanels,
      render() {
        return <RightSidebarPluginsPanel />;
      },
    });
    return () => setToolkitExtraHost(null);
  }, [hasPluginPanels]);
}
