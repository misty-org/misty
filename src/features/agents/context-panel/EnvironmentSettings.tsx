import { useEffect, useState, type ReactElement } from "react";
import {
  AlignLeft,
  Box,
  Brain,
  Cpu,
  FastForward,
  Folder,
  Monitor,
  Pencil,
  Plug,
  RotateCcw,
  ShieldCheck,
  SlidersHorizontal,
  ScrollText,
  Wrench,
} from "lucide-react";
import {
  ActivityPanel,
  BackButton,
  ConfigurationField,
  ConfigurationGroup,
  ConfigurationLink,
  IconButton,
  ListRow,
  Mark,
  PaneLoading,
  Text,
  hasMark,
} from "@misty/ui";
import type { AgentProfile } from "@/shared/schemas";
import { requestAgentSettings } from "@/shared/lib/open_agent_settings";
import { requestOpenRoute } from "@/shared/lib/open_route";
import { ENGINE_NAMES, type EngineId } from "@/features/engine-config/channels";
import { useAgentPace } from "@/features/agents/spaces-gateway/spaces_gateway";
import { useComputerKit } from "@/features/agents/kit/agent_kit";
import { agentAccountId } from "@/features/agents/personal/agent_account";
import { findThreadPlace } from "@/features/agents/channel-threads/thread_store";
import {
  deviceDisplayLabel,
  resolveChannelDevice,
  useChannelDevicesStore,
} from "@/features/agents/channel-threads/channel_hosting";
import { mistyEngine, usablePick } from "@/features/agents/engines/engines_api";
import { useEngineModels } from "@/features/agents/conversations/composer/controls/ComposerControls";
import {
  useChatChoices,
  useComposerChoices,
} from "@/features/agents/conversations/composer/controls/composer_choices";
import { useChatDialog, useSidePanel } from "./side_panel_store";
import { SessionMcpStatus } from "./SessionMcpStatus";
import { AlwaysGrantRows } from "./AlwaysGrantRows";
import { AgentFolders } from "./AgentFolders";

function ChannelDevice({ channelId, spaceId }: { channelId: string; spaceId: string }) {
  const local = useChannelDevicesStore((state) => state.localDeviceId);
  const result = useChannelDevicesStore((state) => state.byChannel[channelId]);
  const picked = useChannelDevicesStore((state) => state.pickedByChannel[channelId]);
  const [failed, setFailed] = useState(false);
  const [attempt, retry] = useState(0);
  useEffect(() => {
    if (!channelId || !spaceId || result) return;
    let active = true;
    setFailed(false);
    void useChannelDevicesStore
      .getState()
      .load(spaceId, channelId)
      .catch(() => {
        if (active) setFailed(true);
      });
    return () => {
      active = false;
    };
  }, [channelId, spaceId, result, attempt]);
  if (!channelId || !spaceId)
    return <ConfigurationField label="Device" icon={Monitor} value="This device" />;
  if (!result)
    return (
      <PaneLoading
        row
        label="Devices"
        error={failed ? "Couldn’t load devices." : null}
        onRetry={() => retry((n) => n + 1)}
      />
    );
  const decision = resolveChannelDevice(result, picked, local);
  const selected = decision.status === "selected" ? decision.device : null;
  const choose = (value: string) =>
    useChannelDevicesStore.getState().setPicked(channelId, value || undefined);
  const options = result.devices.map((device) => ({
    value: device.id,
    label: deviceDisplayLabel(device),
    disabled: !device.ready,
    reason: !device.ready ? "Unavailable" : undefined,
  }));
  const prompt = options.some((item) => !item.disabled) ? "Choose device" : "No device ready";
  return (
    <ConfigurationField
      label="Device"
      icon={Monitor}
      value={selected?.id ?? ""}
      source={picked && picked === selected?.id ? "Override" : "Channel"}
      options={selected ? options : [{ label: prompt, value: "", disabled: true }, ...options]}
      onValueChange={choose}
      action={
        picked && (
          <IconButton label="Reset device" onClick={() => choose("")}>
            <RotateCcw />
          </IconButton>
        )
      }
    />
  );
}

type Page = "Instructions" | "Skills" | "Tools" | "Folders" | "Permissions";

export function EnvironmentSettings({
  conversationId,
  agent,
  channelName,
  channelId,
  onBack,
}: {
  conversationId: string;
  agent: AgentProfile;
  channelName?: string;
  channelId?: string;
  onBack(): void;
}) {
  const [page, setPage] = useState<Page>();
  const place = findThreadPlace(conversationId);
  const pace = useAgentPace((state) => state.mode);
  const togglePace = useAgentPace((state) => state.toggleMode);
  const kit = useComputerKit();
  const chosen = agent.connectors ?? [];
  const disconnected = kit && chosen.some((id) => !kit.connectors.some((item) => item.id === id));
  const engine = agent.engine || mistyEngine;
  const mark = hasMark("engine:" + engine) ? "engine:" + engine : "misty";
  const models = useEngineModels(engine);
  const choices = useChatChoices(conversationId);
  const model = usablePick(engine, models, choices.model);
  const options: { value: string; label: string; icon?: ReactElement }[] = [
    { value: "", label: "Default" },
    ...(models ?? [])
      .filter((item) => item.id)
      .map((item) => ({
        value: item.id,
        label: item.runs || item.label,
        icon: <Mark of={mark} />,
      })),
  ];
  if (model && !options.some((item) => item.value === model))
    options.push({ value: model, label: model, icon: <Mark of={mark} /> });
  const chooseModel = (value: string) => {
    if (value !== model)
      useComposerChoices
        .getState()
        .choose(agentAccountId(), conversationId, { model: value, effort: "" });
  };
  const defaults = () => {
    if (agent.space_id)
      requestOpenRoute(
        "/spaces/" +
          encodeURIComponent(agent.space_id) +
          "/agents?agent=" +
          encodeURIComponent(agent.id),
        true,
      );
    else requestAgentSettings(agent.id);
  };
  const items = page === "Skills" ? agent.skills : agent.mcp_servers;
  const source = "From " + agent.name;
  return (
    <ActivityPanel label="Environment">
      <div key={page ?? "overview"} className="flex shrink-0 flex-col px-3 pb-3">
        <div className="flex items-center gap-2 py-1">
          <BackButton onClick={() => (page ? setPage(undefined) : onBack())} />
          {!page && <SlidersHorizontal aria-hidden />}
          <Text weight="medium">{page ?? "Environment"}</Text>
        </div>
        {!page && (
          <>
            <div className="flex items-center gap-3 py-3">
              <Mark of={mark} size={36} />
              <div className="flex min-w-0 flex-1 flex-col">
                <Text weight="semibold" size="page">
                  {agent.name}
                </Text>
                <Text size="meta" tone="muted">
                  {[
                    "v" + (agent.revision ?? agent.version),
                    channelName ? "#" + channelName : agent.description,
                  ]
                    .filter(Boolean)
                    .join(", ")}
                </Text>
              </div>
              <IconButton label="Agent configuration" onClick={defaults}>
                <Pencil />
              </IconButton>
            </div>
            <ConfigurationGroup>
              <ConfigurationField
                label="Engine"
                icon={Cpu}
                source={source}
                mark={<Mark of={mark} />}
                value={
                  ENGINE_NAMES[engine as EngineId] || (engine === mistyEngine ? "Misty" : engine)
                }
              />
              <ConfigurationField
                label="Model"
                icon={Box}
                source={model ? "Override" : "Engine default"}
                value={options.length > 1 ? model : "Default"}
                options={options.length > 1 ? options : undefined}
                onValueChange={chooseModel}
                action={
                  model && (
                    <IconButton label="Reset model" onClick={() => chooseModel("")}>
                      <RotateCcw />
                    </IconButton>
                  )
                }
              />
              <ChannelDevice
                spaceId={place?.spaceId ?? agent.space_id}
                channelId={place?.channelId ?? channelId ?? ""}
              />
              <ConfigurationField
                label="Pace"
                icon={FastForward}
                value={pace}
                options={[
                  { value: "fast", label: "Fast" },
                  { value: "human", label: "Natural" },
                ]}
                onValueChange={(value) => {
                  if (value !== pace) togglePace();
                }}
              />
            </ConfigurationGroup>
            <ConfigurationGroup>
              <ConfigurationLink
                label="Instructions"
                icon={AlignLeft}
                onOpen={() => setPage("Instructions")}
              />
              <ConfigurationLink
                label="Skills"
                icon={ScrollText}
                value={agent.skills?.length ?? 0}
                onOpen={() => setPage("Skills")}
              />
              <ConfigurationLink
                label="Tools"
                icon={Wrench}
                value={agent.mcp_servers?.length ?? 0}
                onOpen={() => setPage("Tools")}
              />
              <ConfigurationLink
                label="Connectors"
                icon={Plug}
                value={disconnected ? "Disconnected" : chosen.length}
                onOpen={() => useChatDialog.getState().show({ kind: "connectors" })}
              />
              <ConfigurationLink label="Folders" icon={Folder} onOpen={() => setPage("Folders")} />
              {!agent.system_managed && (
                <ConfigurationLink
                  label="Memory"
                  icon={Brain}
                  value="Channel"
                  onOpen={() => useChatDialog.getState().show({ kind: "memory" })}
                />
              )}
            </ConfigurationGroup>
            <ConfigurationGroup>
              <ConfigurationLink
                label="Permissions"
                icon={ShieldCheck}
                onOpen={() => setPage("Permissions")}
              />
            </ConfigurationGroup>
          </>
        )}
        {page && (
          <ConfigurationGroup>
            {page === "Folders" && (
              <AgentFolders
                agentId={agent.id}
                onOpen={() => useSidePanel.getState().open("files")}
              />
            )}
            {page === "Tools" && engine === "claude" && (
              <SessionMcpStatus conversationId={conversationId} />
            )}
            {page === "Tools" && engine && engine !== "claude" && (
              <Text size="meta" tone="muted" wrap>
                Live MCP inspection is available for Claude Code sessions only.
              </Text>
            )}
            {page === "Permissions" && (
              <AlwaysGrantRows conversationId={conversationId} showEmpty />
            )}
            {page === "Instructions" && (
              <Text wrap className="whitespace-pre-wrap">
                {agent.instructions || "No instructions yet."}
              </Text>
            )}
            {(page === "Tools" || page === "Skills") &&
              (items?.length ? (
                items.map((id) => (
                  <ListRow
                    key={id}
                    label={
                      page === "Tools"
                        ? (kit?.mcp_servers.find((item) => item.id === id)?.name ?? id)
                        : id
                    }
                    leading={hasMark(id) ? <Mark of={id} /> : undefined}
                  />
                ))
              ) : (
                <Text wrap tone="muted">
                  No {page.toLowerCase()} enabled.
                </Text>
              ))}
            {page !== "Folders" && page !== "Permissions" && (
              <ConfigurationLink
                label="Defaults"
                icon={Pencil}
                value={agent.name}
                onOpen={defaults}
              />
            )}
          </ConfigurationGroup>
        )}
      </div>
    </ActivityPanel>
  );
}
