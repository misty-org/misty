import { ExternalLink } from "lucide-react";
import { useEffect } from "react";
import { useToolStore, type ToolProgress, type ToolView } from "@/features/tools";
import { openExternalLink } from "@/shared/platform/open_external_link";
import {
  Button,
  MenuItem,
  SettingsRow,
  SettingsSection,
  StoreCard,
  StoreCards,
  StoreInfo,
  StoreSection,
  StoreSheet,
  StoreSheetSection,
  Text,
  useConfirmDelete,
  type StoreFact,
} from "@misty/ui";
import { matching } from "./explore_index";
import { useExploreQuery, type BarAction } from "./explore_view";
import { useExploreNav } from "./explore_view";
import { ActionButton } from "./ListingRows";
import { MakerTile, pluginMaker, sourceLabel } from "./PluginMaker";

const megabytes = (bytes: number) => `${Math.max(1, Math.round(bytes / 1_000_000))} MB`;

export function useExploreTools() {
  const tools = useToolStore((state) => state.tools);
  const progress = useToolStore((state) => state.progress);
  const failures = useToolStore((state) => state.failures);
  useEffect(() => {
    if (!useToolStore.getState().tools) void useToolStore.getState().load();
  }, []);
  const stateOf = (tool: ToolView) => {
    const coming: ToolProgress | undefined = progress[tool.id];
    return { coming, downloading: Boolean(coming) || tool.installing, failure: failures[tool.id] };
  };
  return { tools, stateOf };
}

function toolProgress(coming: ToolProgress | undefined, downloading: boolean) {
  if (!coming) return downloading ? { value: 0 } : undefined;
  if (coming.phase === "unpacking") return { value: 1 };
  return { value: coming.total ? coming.received / coming.total : 0 };
}

function toolAction(
  tool: ToolView,
  downloading: boolean,
  coming: ToolProgress | undefined,
): BarAction | null {
  const progress = toolProgress(coming, downloading);
  const install = () => void useToolStore.getState().install(tool.id);
  if (tool.installed && tool.update)
    return { label: "Update", variant: "get", progress, onClick: install };
  if (tool.installed || tool.foundElsewhere) return null;
  return { label: "Get", variant: "get", progress, onClick: install };
}

function toolState(tool: ToolView): { state: "on" | "off"; line: string } {
  if (tool.installed) return { state: "on", line: "Ready" };
  if (tool.foundElsewhere) return { state: "on", line: "On this computer" };
  return { state: "off", line: "Not installed" };
}

function ToolLogo({ tool, size = "item" }: { tool: ToolView; size?: "item" | "sheet" }) {
  return (
    <MakerTile
      maker={pluginMaker({ author: tool.maker, link: tool.source })}
      name={tool.name}
      size={size}
    />
  );
}

function ToolCard({ tool }: { tool: ToolView }) {
  const nav = useExploreNav();
  const { stateOf } = useExploreTools();
  const { coming, downloading, failure } = stateOf(tool);
  const { state, line } = toolState(tool);
  return (
    <StoreCard
      logo={<ToolLogo tool={tool} />}
      title={tool.name}
      state={state}
      line={failure ?? line}
      action={<ActionButton action={toolAction(tool, downloading, coming)} label={tool.name} />}
      onOpen={() => nav.open({ kind: "tool", id: tool.id })}
    />
  );
}

export function ToolsSection() {
  const query = useExploreQuery();
  const tools = matching(useExploreTools().tools ?? [], query, (tool) => [
    tool.name,
    tool.description,
    tool.maker,
  ]);
  if (!tools.length) return null;
  return (
    <StoreSection title="Tools">
      <StoreCards label="Tools">
        {tools.map((tool) => (
          <ToolCard key={tool.id} tool={tool} />
        ))}
      </StoreCards>
    </StoreSection>
  );
}

export function useHeldToolCount() {
  const { tools } = useExploreTools();
  return (tools ?? []).filter((tool) => tool.installed).length;
}

export function HeldTools() {
  const query = useExploreQuery();
  const { tools } = useExploreTools();
  const held = matching(
    (tools ?? []).filter((tool) => tool.installed),
    query,
    (tool) => [tool.name, tool.description, tool.maker],
  );
  if (!held.length) return null;
  return (
    <StoreSection title="Tools">
      <StoreCards label="Tools on this computer">
        {held.map((tool) => (
          <ToolCard key={tool.id} tool={tool} />
        ))}
      </StoreCards>
    </StoreSection>
  );
}

export function ToolSheet({ id, onClose }: { id: string; onClose: () => void }) {
  const { tools } = useExploreTools();
  const tool = tools?.find((one) => one.id === id);
  return tool ? <ToolDetails tool={tool} onClose={onClose} /> : null;
}

function ToolDetails({ tool, onClose }: { tool: ToolView; onClose: () => void }) {
  const { stateOf } = useExploreTools();
  const { coming, downloading, failure } = stateOf(tool);
  const action = toolAction(tool, downloading, coming);
  const { confirm, dialog } = useConfirmDelete();
  const status = tool.installed
    ? "Ready"
    : tool.foundElsewhere
      ? "On this computer"
      : "Not installed";
  const facts: StoreFact[] = [
    { label: "Status", value: status },
    { label: "Version", value: tool.version ?? tool.latest },
    ...(tool.size ? [{ label: "Size", value: megabytes(tool.size) }] : []),
    ...(tool.license ? [{ label: "License", value: tool.license }] : []),
  ];
  const remove = () =>
    void confirm({
      title: `Uninstall ${tool.name}?`,
      what: `${tool.name} is deleted from this computer. You can get it again here.`,
      confirmLabel: "Uninstall",
      onConfirm: () => useToolStore.getState().remove(tool.id),
    });
  return (
    <StoreSheet
      open
      onOpenChange={(open) => !open && onClose()}
      logo={<ToolLogo tool={tool} size="sheet" />}
      title={tool.name}
      maker={tool.maker}
      action={<ActionButton action={action} size="md" label={tool.name} />}
      uninstall={tool.installed ? { onSelect: remove, disabled: downloading } : undefined}
      menu={
        <MenuItem
          icon={ExternalLink}
          label="Open website"
          onSelect={() => void openExternalLink(tool.source)}
        />
      }
      facts={facts}
    >
      {tool.description || failure ? (
        <Text as="p" size="body" wrap className="m-0">
          {failure ?? tool.description}
        </Text>
      ) : null}
      {tool.installed ? (
        <SettingsSection title="On this computer">
          <SettingsRow
            label={tool.version ? `Version ${tool.version}` : "Version"}
            description={tool.update ? `${tool.latest} is out` : "Up to date"}
          >
            {tool.update ? (
              <Button
                size="sm"
                disabled={downloading}
                onClick={() => void useToolStore.getState().install(tool.id)}
              >
                Update
              </Button>
            ) : null}
          </SettingsRow>
        </SettingsSection>
      ) : null}
      <StoreSheetSection title="Information">
        <StoreInfo
          items={[
            { label: "Made by", value: tool.maker },
            ...(tool.license ? [{ label: "License", value: tool.license }] : []),
            { label: "Source", value: sourceLabel(tool.source) },
            { label: "Installs", value: "From the maker's release" },
          ]}
        />
      </StoreSheetSection>
      {dialog}
    </StoreSheet>
  );
}
