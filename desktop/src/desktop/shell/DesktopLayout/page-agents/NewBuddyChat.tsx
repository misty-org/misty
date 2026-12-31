import { useEffect, useMemo, useRef, useState } from "react";
import { Bot, BotMessageSquare } from "lucide-react";
import {
  AgentLogo,
  Command,
  CommandEmpty,
  CommandGroup,
  CommandInput,
  CommandItem,
  CommandList,
  ComposerDock,
  EmptyState,
  MenuTrigger,
  PaneLoading,
  Popover,
  PopoverContent,
  PopoverTrigger,
  type ActionBarItem,
} from "@misty-ui/desktop";
import { engineName, hasChat } from "@misty/work/engines/engineNames";
import { useDefaultEngine, type InstalledTerminalAgent } from "@/features/agents";
import { pickBuddyEngine, useBuddyState } from "@/features/buddy";
import { openHubSection } from "@/shared/lib/hubRoute";
import {
  filesToSend,
  useChatFiles,
  wordsFor,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/chatFiles";
import { registerNewChat } from "@/desktop/shell/DesktopLayout/build-page/workspaces/newChat";
import { ThreadComposer } from "@/desktop/shell/DesktopLayout/build-page/workspaces/ThreadComposer";
import { useSessionDraft } from "@/desktop/shell/DesktopLayout/build-page/workspaces/useSessionDraft";
import { availableExtraAgents } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspaceAgentCatalog";
import { stageWorkspacePrompt } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspaceSessionViewHelpers";
import type { PageContextInput } from "./anyPageContext";
import { AnyPageNote } from "./AnyPageNote";
import { buddyWorkspaceId } from "./pageWorkspace";

const cachedExtrasByScope = new Map<string, InstalledTerminalAgent[]>();

interface InstalledEngineChoice {
  id: string;
  name: string;
}

/** Buddy before its first message: which agent answers, and the composer. */
export function NewBuddyChat({
  scope,
  account,
  spaceId,
  context,
  buddyName,
  onStarted,
}: {
  scope: string;
  account: string;
  spaceId?: string;
  context: PageContextInput;
  buddyName: string;
  onStarted(chat: string, engine: string): void;
}) {
  const workspaceId = buddyWorkspaceId(account);
  const { engine: usual, choices, ready, failed, retry } = useDefaultEngine();
  const [extras, setExtras] = useState<InstalledTerminalAgent[]>(
    () => cachedExtrasByScope.get(scope) ?? [],
  );
  const { engineId: picked, availableEngines } = useBuddyState().state;
  const [pickerOpen, setPickerOpen] = useState(false);
  const [draft, setDraft] = useSessionDraft("global-page-agent", workspaceId, "new");
  const {
    files,
    setFiles,
    composer: fileProps,
  } = useChatFiles("global-page-agent", workspaceId, "new");
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  useEffect(() => {
    let active = true;
    void availableExtraAgents(scope).then((found) => {
      cachedExtrasByScope.set(scope, found);
      if (active) setExtras(found);
    });
    return () => {
      active = false;
    };
  }, [scope]);

  const engines = useMemo<InstalledEngineChoice[]>(() => {
    const byId = new Map<string, InstalledEngineChoice>();
    for (const item of choices) {
      if (hasChat(item.id)) byId.set(item.id, { id: item.id, name: item.name });
    }
    for (const extra of extras) {
      if (hasChat(extra.id) && !byId.has(extra.id)) {
        byId.set(extra.id, { id: extra.id, name: engineName(extra.id) });
      }
    }
    const found = [...byId.values()];
    // The same agent answers on screen, so only those that can do both are offered.
    return availableEngines.length
      ? found.filter(({ id }) => availableEngines.some((able) => able.id === id))
      : found;
  }, [availableEngines, choices, extras]);

  const engine =
    engines.find(({ id }) => id === picked) ??
    engines.find(({ id }) => id === usual?.id) ??
    engines[0];

  if (!ready || failed) {
    return (
      <PaneLoading
        label="Looking for your agents"
        what="Agents"
        error={failed ? "Check your installed agents, then try again." : null}
        onRetry={retry}
      />
    );
  }

  if (!engine) {
    return (
      <EmptyState
        icon={Bot}
        title="Install an agent to begin"
        action={{ label: "Open Hub", onClick: () => openHubSection("engines-clis") }}
      />
    );
  }

  const submit = () => {
    const words = wordsFor(draft, files);
    if (!words) return;
    const chat = registerNewChat({
      account,
      workspaceId,
      workspaceName: buddyName,
      agentName: engine.name,
      engine: engine.id,
      spaceId,
      working: true,
    });
    stageWorkspacePrompt(chat, words, filesToSend(files));
    setDraft("");
    setFiles([]);
    onStarted(chat, engine.id);
  };

  const logo = <AgentLogo agent={engine.id} name={engine.name} />;
  const items: ActionBarItem[] = [
    {
      id: "agent",
      icon: logo,
      label: engine.name,
      priority: 10,
      shrink: true,
      render: (mode) => (
        <Popover open={pickerOpen} onOpenChange={setPickerOpen}>
          <PopoverTrigger asChild>
            <MenuTrigger
              kind="popover"
              label="Agent"
              value={engine.name}
              icon={logo}
              iconOnly={mode === "icon"}
              chevron={mode !== "icon"}
            />
          </PopoverTrigger>
          <PopoverContent align="start" side="top" size="sm" kind="list" data-misty-layer-portal>
            <Command>
              <CommandInput placeholder="Search agents…" />
              <CommandList>
                <CommandEmpty>No installed agents match.</CommandEmpty>
                <CommandGroup>
                  {engines.map((candidate) => (
                    <CommandItem
                      key={candidate.id}
                      value={candidate.id}
                      icon={<AgentLogo agent={candidate.id} name={candidate.name} />}
                      label={candidate.name}
                      keywords={[candidate.name, candidate.id]}
                      onSelect={() => {
                        pickBuddyEngine(candidate.id);
                        setPickerOpen(false);
                      }}
                    />
                  ))}
                </CommandGroup>
              </CommandList>
            </Command>
          </PopoverContent>
        </Popover>
      ),
    },
  ];

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex min-h-0 flex-1 overflow-y-auto">
        <EmptyState
          icon={BotMessageSquare}
          title={`Ask ${buddyName} anything`}
          line="It can see the page you have open, unless you stop sharing it."
        />
      </div>
      <ComposerDock column>
        <AnyPageNote context={context} />
        <ThreadComposer
          value={draft}
          setDraft={setDraft}
          {...fileProps}
          working={false}
          usage={{ conversationId: "", engine: engine.id }}
          textareaRef={textareaRef}
          onSubmit={submit}
          items={items}
          placeholder={`Ask ${buddyName} anything…`}
        />
      </ComposerDock>
    </div>
  );
}
