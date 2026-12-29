import { McpServersSection } from "@/features/engine-config/mcp";
import { ExtensionsPage } from "./ExtensionsPage";
import { HubColumn, HubSection } from "./HubColumn";
import type { ExtensionView } from "./hub_parts";
import { useExtensionHub } from "./use_extension_hub";

export interface ExtensionsPartProps {
  view: ExtensionView;
  onView(view: ExtensionView): void;
}

/** This computer's skills and MCP servers. */
export function HubExtensions(props: ExtensionsPartProps) {
  const hub = useExtensionHub();
  return (
    <ExtensionsPage
      {...props}
      hub={hub}
      servers={
        <HubColumn>
          <HubSection id="mcp-servers" title="MCP servers">
            <McpServersSection />
          </HubSection>
        </HubColumn>
      }
    />
  );
}
