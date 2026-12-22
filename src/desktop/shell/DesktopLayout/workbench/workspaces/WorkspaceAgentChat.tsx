import { useMemo, useState, type ReactNode } from "react";
import { Wrench } from "lucide-react";
import {
  Button,
  ChannelHeader,
  ComposerDock,
  MenuRadioGroup,
  MenuRadioItem,
  Text,
  devicePlatform,
  type ActionBarItem,
  type WorkspaceEntry,
} from "@misty/ui";
import {
  AgentWorkspaceFrame,
  DraftDictation,
  MistyComposer,
  chatToolInfo,
  sidePanelShown,
  useSidePanel,
  type TerminalAgentId,
} from "@/features/agents";
import type { AgentProfile } from "@/shared/schemas";
import { failureText } from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import { useWorkComposerControls } from "./use_work_composer_controls";
import { engineIcon } from "./workspace_engine_icon";
import type { WorkspaceAgentLauncher } from "./use_workspace_agent_launcher";
import type { useVerifiedFolder } from "./workspace_folder";
import { workspaceAgentProfile, workspaceChatId } from "./workspace_agent_profile";
type VerifiedFolder = NonNullable<ReturnType<typeof useVerifiedFolder>["folder"]>;

interface WorkspaceAgentChatProps {
  tabs: ReactNode;
  prompt: string;
  selectedEngine?: TerminalAgentId;
  onChooseEngine(engine: TerminalAgentId): void;
  setSelectedEngine(engine: TerminalAgentId): void;
  launcher: WorkspaceAgentLauncher;
  setPrompt: React.Dispatch<React.SetStateAction<string>>;
  account: string;
  scope: string;
  spaceId?: string;
  personalSpace?: boolean;
  entry: WorkspaceEntry;
  folder?: VerifiedFolder;
  textareaRef: React.RefObject<HTMLTextAreaElement | null>;
  busy: boolean;
  verifiedBusy: boolean;
  overview?: ReactNode;
  recovery?: ReactNode;
  onEditWorkspace(): void;
  onManageEngines(): void;
  onSessionStarted(): void;
}

function localPlatformInfo(): { platform: ReturnType<typeof devicePlatform>; label: string } {
  const raw =
    typeof navigator !== "undefined" ? `${navigator.platform} ${navigator.userAgent}` : "";
  const lower = raw.toLowerCase();
  if (lower.includes("mac")) return { platform: devicePlatform("macos"), label: "Mac" };
  if (lower.includes("win")) return { platform: devicePlatform("windows"), label: "Windows" };
  return { platform: devicePlatform("linux"), label: "Linux" };
}

function EngineRadioList({
  value,
  options,
  onChange,
}: {
  value: TerminalAgentId;
  options: readonly { value: TerminalAgentId; label: string }[];
  onChange(next: TerminalAgentId): void;
}) {
  return (
    <MenuRadioGroup
      value={value}
      onValueChange={(next: string) => onChange(next as TerminalAgentId)}
    >
      {options.map((option) => (
        <MenuRadioItem
          key={option.value}
          value={option.value}
          icon={engineIcon(option.value)}
          label={option.label}
        />
      ))}
    </MenuRadioGroup>
  );
}

export function WorkspaceAgentChat({
  tabs,
  textareaRef,
  prompt,
  setPrompt,
  selectedEngine,
  onChooseEngine,
  setSelectedEngine,
  launcher,
  account,
  scope,
  spaceId,
  personalSpace = true,
  entry,
  folder,
  busy,
  verifiedBusy,
  overview,
  recovery,
  onEditWorkspace,
  onManageEngines,
  onSessionStarted,
}: WorkspaceAgentChatProps) {
  const { options: engineOptions, launching, discover } = launcher;
  const [launchError, setLaunchError] = useState<string | null>(null);

  const activeOption = engineOptions.find((option) => option.value === selectedEngine);
  const activeEngine = activeOption?.value;
  const activeEngineLabel = activeOption?.label;

  const conversationId = workspaceChatId(entry.id);
  const sideShown = useSidePanel(sidePanelShown);
  const overviewOpen = useSidePanel((state) => state.activity);

  const agentProfile = useMemo<AgentProfile>(
    () =>
      workspaceAgentProfile(entry.id, activeEngineLabel ?? entry.name, {
        account,
        spaceId,
        engine: activeEngine,
      }),
    [account, activeEngine, activeEngineLabel, entry.id, entry.name, spaceId],
  );

  async function submitPrompt() {
    const trimmed = prompt.trim();
    if (launching || busy || verifiedBusy || launcher.loading) return;
    if (!folder?.path) {
      setLaunchError("Link a local folder to start an agent in this workspace.");
      return;
    }
    if (!activeEngine || !activeEngineLabel) {
      setLaunchError("Install a coding agent CLI in Settings before starting a session.");
      return;
    }
    setLaunchError(null);
    try {
      if (await launcher.start(activeEngine, trimmed)) onSessionStarted();
    } catch (cause) {
      setLaunchError(failureText(cause));
    }
  }

  const headerActions = useMemo<ActionBarItem[]>(() => {
    return [
      {
        id: "activity",
        icon: chatToolInfo.activity.icon,
        label: chatToolInfo.activity.name,
        priority: 4,
        pressed: overviewOpen,
        onSelect: () => useSidePanel.getState().toggleActivity(),
      },
      ...(!sideShown || overviewOpen
        ? [
            {
              id: "tools",
              icon: Wrench,
              label: "Toolkit",
              priority: 3,
              pressed: false,
              onSelect: () => useSidePanel.getState().togglePanel(),
            },
          ]
        : []),
    ];
  }, [overviewOpen, sideShown]);

  const header = (
    <ChannelHeader
      name={entry.name}
      navigation={tabs}
      actionsLabel="Workspace tools"
      actions={headerActions}
    />
  );

  const localDevice = useMemo(() => localPlatformInfo(), []);
  const { items: runtimeItems, deviceControl } = useWorkComposerControls({
    account,
    scope,
    conversationId: workspaceChatId(entry.id),
    engine: activeEngine,
    localDevice,
    disabled: launching || busy,
  });
  const composerItems = runtimeItems;

  const placeholder = !folder?.path
    ? "Link a local folder to start an agent…"
    : !activeEngineLabel
      ? launcher.loading
        ? `Message ${entry.name}…`
        : "Install a coding agent CLI in Settings…"
      : `Message ${activeEngineLabel} in ${entry.name}…`;

  return (
    <AgentWorkspaceFrame
      agent={agentProfile}
      conversations={[]}
      conversationId={conversationId}
      channelId={conversationId}
      channelName={entry.name}
      workingFolder={folder?.path}
      tools
      reviewOwner={spaceId && account ? { account, spaceId, personal: personalSpace } : undefined}
      header={header}
      overview={overview}
    >
      <div
        data-workspace-agent-chat=""
        className="flex h-full min-h-0 min-w-0 flex-1 flex-col bg-pane text-[var(--workbench-foreground)]"
      >
        <div className="flex min-h-0 flex-1 flex-col overflow-y-auto px-6 py-5">
          <div className="mx-auto flex w-full max-w-3xl flex-1 flex-col gap-3">
            {recovery}
            {!selectedEngine && engineOptions.length > 0 && (
              <div className="flex flex-wrap gap-2">
                {engineOptions.map((engine) => (
                  <Button
                    key={engine.value}
                    variant="secondary"
                    onClick={() => onChooseEngine(engine.value)}
                  >
                    {engine.label}
                  </Button>
                ))}
              </div>
            )}
            {!verifiedBusy && !recovery && (
              <div className="flex flex-col gap-1">
                {!folder?.path ? (
                  <div className="pt-2">
                    <Button variant="secondary" onClick={onEditWorkspace}>
                      Link folder
                    </Button>
                  </div>
                ) : !launcher.loading && !launcher.error && engineOptions.length === 0 ? (
                  <>
                    <Text size="meta" tone="muted" wrap>
                      No supported coding agent CLI is installed yet.
                    </Text>
                    <div className="pt-2">
                      <Button variant="secondary" onClick={onManageEngines}>
                        Manage engines
                      </Button>
                    </div>
                  </>
                ) : null}
              </div>
            )}
          </div>
        </div>
        {(selectedEngine || !engineOptions.length) && (
          <ComposerDock>
            <MistyComposer
              disabled={!selectedEngine}
              value={prompt}
              onChange={setPrompt}
              textareaRef={textareaRef}
              onSubmit={() => void submitPrompt()}
              busy={launching || busy || verifiedBusy}
              sendBlocked={!folder?.path || !activeEngine || Boolean(launcher.loading)}
              validationMessage={
                launchError ??
                (launcher.error ? "Couldn’t check installed coding agent CLIs." : undefined)
              }
              items={composerItems}
              end={
                <>
                  {deviceControl}
                  <DraftDictation
                    textarea={textareaRef}
                    setDraft={setPrompt}
                    reportError={(message) => setLaunchError(message)}
                  />
                </>
              }
              placeholder={placeholder}
            />
          </ComposerDock>
        )}
      </div>
    </AgentWorkspaceFrame>
  );
}
