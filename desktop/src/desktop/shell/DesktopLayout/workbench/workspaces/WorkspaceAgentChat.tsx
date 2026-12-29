import { useMemo, type ReactNode } from "react";
import { Folder, FolderSearch, Wrench } from "lucide-react";
import {
  AgentLogo,
  Button,
  ChannelHeader,
  ComposerDock,
  ComposerStatusRow,
  EmptyState,
  Text,
  devicePlatform,
  notify,
  type ActionBarItem,
  type WorkspaceEntry,
} from "@misty/ui";
import {
  chatToolInfo,
  sidePanelShown,
  useSidePanel,
  type TerminalAgentId,
} from "@/features/agents";
import { AgentWorkspaceFrame } from "@/features/agents/work_screens";
import type { AgentProfile } from "@/shared/schemas";
import { failureText } from "@/desktop/shell/DesktopLayout/workbench/worktrees";
import { useSlashCommandMenu } from "@/features/agents/composer_controls";
import { filesToSend, useChatFiles, wordsFor } from "./chat_files";
import { ThreadComposer } from "./ThreadComposer";
import { useWorkComposerControls } from "./WorkComposerControls";
import type { WorkspaceAgentLauncher } from "./use_workspace_agent_launcher";
import type { useVerifiedFolder } from "./workspace_folder";
import { workspaceAgentProfile, workspaceChatId } from "./workspace_agent_profile";
type VerifiedFolder = NonNullable<ReturnType<typeof useVerifiedFolder>["folder"]>;

interface WorkspaceAgentChatProps {
  tabs: ReactNode;
  prompt: string;
  selectedEngine?: TerminalAgentId;
  onChooseEngine(engine: TerminalAgentId): void;
  launcher: WorkspaceAgentLauncher;
  setPrompt: React.Dispatch<React.SetStateAction<string>>;
  account: string;
  scope: string;
  spaceId?: string;
  entry: WorkspaceEntry;
  folder?: VerifiedFolder;
  textareaRef: React.RefObject<HTMLTextAreaElement | null>;
  busy: boolean;
  verifiedBusy: boolean;
  overview?: ReactNode;
  recovery?: ReactNode;
  /** What the panel itself offers, such as docking another chat beside it. */
  panelActions?: readonly ActionBarItem[];
  onEditWorkspace(): void;
  onManageEngines(): void;
  onSessionStarted(): void;
}

const tellError = (message: string) => notify({ tone: "error", message });

function localPlatformInfo(): { platform: ReturnType<typeof devicePlatform>; label: string } {
  const raw =
    typeof navigator !== "undefined" ? `${navigator.platform} ${navigator.userAgent}` : "";
  const lower = raw.toLowerCase();
  if (lower.includes("mac")) return { platform: devicePlatform("macos"), label: "Mac" };
  if (lower.includes("win")) return { platform: devicePlatform("windows"), label: "Windows" };
  return { platform: devicePlatform("linux"), label: "Linux" };
}

export function WorkspaceAgentChat({
  tabs,
  textareaRef,
  prompt,
  setPrompt,
  selectedEngine,
  onChooseEngine,
  launcher,
  account,
  scope,
  spaceId,
  entry,
  folder,
  busy,
  verifiedBusy,
  overview,
  recovery,
  panelActions,
  onEditWorkspace,
  onManageEngines,
  onSessionStarted,
}: WorkspaceAgentChatProps) {
  const { options: engineOptions, launching, elsewhere } = launcher;

  const { files, setFiles, composer: fileProps } = useChatFiles(scope, entry.id);

  const activeOption = engineOptions.find((option) => option.value === selectedEngine);
  const activeEngine = activeOption?.value;
  const activeEngineLabel = activeOption?.label;
  const slashMenu = useSlashCommandMenu({
    value: prompt,
    onChange: setPrompt,
    textareaRef,
    engine: activeEngine,
    folder: folder?.path ?? "",
    // The commands listed here are this computer's own.
    disabled: !selectedEngine || Boolean(launcher.elsewhere),
  });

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
    const words = wordsFor(prompt, files);
    if (launching || busy || verifiedBusy || launcher.loading) return;
    if (!folder?.path) {
      tellError("Link a local folder to start an agent in this workspace.");
      return;
    }
    if (!activeEngine || !activeEngineLabel) {
      tellError(
        elsewhere
          ? `Install a coding agent CLI on ${elsewhere.name} before starting a session.`
          : "Install an agent in Hub › Agents before starting a session.",
      );
      return;
    }
    try {
      if (!(await launcher.start(activeEngine, words, filesToSend(files)))) return;
      setFiles([]);
      onSessionStarted();
    } catch (cause) {
      tellError(failureText(cause));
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
      ...(panelActions ?? []),
    ];
  }, [overviewOpen, panelActions, sideShown]);

  const header = (
    <ChannelHeader
      name={entry.name}
      navigation={tabs}
      actionsLabel="Workspace tools"
      actions={headerActions}
    />
  );

  const localDevice = useMemo(() => localPlatformInfo(), []);
  const {
    items: runtimeItems,
    device,
    deviceReadiness,
  } = useWorkComposerControls({
    account,
    scope,
    conversationId: workspaceChatId(entry.id),
    engine: activeEngine,
    localDevice,
    folder: folder?.path,
    workspaceId: entry.id,
    disabled: launching || busy,
  });
  const composerItems = runtimeItems;
  const problem =
    elsewhere?.problem ??
    (launcher.error ? "Couldn’t check installed coding agent CLIs." : undefined);

  const placeholder = !folder?.path
    ? "Link a local folder to start an agent…"
    : !activeEngineLabel
      ? launcher.loading
        ? "Ask anything…"
        : elsewhere
          ? `No coding agent on ${elsewhere.name}…`
          : "Install an agent in Hub › Agents"
      : "Ask anything…";

  return (
    <AgentWorkspaceFrame
      agent={agentProfile}
      conversationId={conversationId}
      channelId={conversationId}
      channelName={entry.name}
      workingFolder={folder?.path}
      tools
      reviewOwner={spaceId && account ? { account, spaceId, personal: false } : undefined}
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
                    icon={<AgentLogo agent={engine.value} name={engine.label} />}
                    onClick={() => onChooseEngine(engine.value)}
                  >
                    {engine.label}
                  </Button>
                ))}
              </div>
            )}
            {!verifiedBusy && !recovery && !folder?.path ? (
              // Nothing can start without a folder, so the page says so in its middle, as the
              // workspace's Files and Changes do, instead of leaving a lone button at the top.
              <div className="flex min-h-0 flex-1">
                <EmptyState
                  icon={FolderSearch}
                  title="Link a folder to start an agent"
                  action={{ label: "Link folder", onClick: onEditWorkspace }}
                />
              </div>
            ) : null}
            {!verifiedBusy && !recovery && folder?.path && (
              <div className="flex flex-col gap-1">
                {!launcher.loading && !launcher.error && engineOptions.length === 0 ? (
                  <>
                    <Text size="meta" tone="muted" wrap>
                      {elsewhere
                        ? `No supported coding agent CLI is installed on ${elsewhere.name}. Install one there, then try again.`
                        : "No supported coding agent CLI is installed yet."}
                    </Text>
                    <div className="pt-2">
                      <Button
                        variant="secondary"
                        onClick={elsewhere ? () => launcher.discover(true) : onManageEngines}
                      >
                        {elsewhere ? "Try again" : "Manage engines"}
                      </Button>
                    </div>
                  </>
                ) : null}
              </div>
            )}
          </div>
        </div>
        {(selectedEngine || !engineOptions.length) && (
          <ComposerDock column>
            <ThreadComposer
              disabled={!selectedEngine}
              value={prompt}
              setDraft={setPrompt}
              {...fileProps}
              textareaRef={textareaRef}
              onKeyDown={slashMenu.onKeyDown}
              popup={slashMenu.popup}
              onSubmit={() => void submitPrompt()}
              working={false}
              busy={launching || busy || verifiedBusy}
              status={problem ? <ComposerStatusRow>{problem}</ComposerStatusRow> : undefined}
              sendBlocked={
                Boolean(problem) ||
                !folder?.path ||
                !activeEngine ||
                Boolean(launcher.loading) ||
                !deviceReadiness.canSend
              }
              usage={{ conversationId, engine: activeEngine, hostId: elsewhere?.hostId }}
              items={composerItems}
              path={[device, { id: "place", icon: Folder, label: entry.name }]}
              placeholder={placeholder}
            />
          </ComposerDock>
        )}
      </div>
    </AgentWorkspaceFrame>
  );
}
