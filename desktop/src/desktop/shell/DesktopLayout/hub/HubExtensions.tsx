import { useState, type ReactNode } from "react";
import type { FramedPageColumn } from "@misty/ui";
import { McpServersSection } from "@/features/engine-config/mcp";
import { ExtensionsPage } from "./ExtensionsPage";
import { HubColumn, HubSection } from "./HubColumn";
import type { ExtensionView } from "./hub_parts";
import { useExtensionHub } from "./use_extension_hub";

export interface ExtensionsPartProps {
  view: ExtensionView;
  onView(view: ExtensionView): void;
  devicePicker?: ReactNode;
  onInspectorChange?: (column: FramedPageColumn | null) => void;
}

/** This computer's skills and MCP servers. */
export function HubExtensions(props: ExtensionsPartProps) {
  const hub = useExtensionHub();
  const [addServerOpen, setAddServerOpen] = useState(false);
  return (
    <ExtensionsPage
      {...props}
      hub={hub}
      onAddMcpServer={() => setAddServerOpen(true)}
      servers={
        <HubColumn>
          <HubSection id="mcp-servers" title="MCP servers">
            <McpServersSection
              addOpenExternal={addServerOpen}
              onAddOpenExternalChange={setAddServerOpen}
            />
          </HubSection>
        </HubColumn>
      }
    />
  );
}
