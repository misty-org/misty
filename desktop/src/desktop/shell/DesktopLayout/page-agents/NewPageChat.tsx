import { useRef, useState } from "react";
import { Bot } from "lucide-react";
import {
  AgentLogo,
  ComposerDock,
  DropdownMenu,
  DropdownMenuContent,
  EmptyState,
  MenuRadioGroup,
  MenuRadioItem,
  MenuTrigger,
  PaneLoading,
  type ActionBarItem,
} from "@misty-ui/desktop";
import { hasChat } from "@misty/work/engines/engineNames";
import { useDefaultEngine } from "@/features/agents";
import { requestOpenRoute } from "@/shared/lib/openRoute";
import {
  filesToSend,
  useChatFiles,
  wordsFor,
} from "@/desktop/shell/DesktopLayout/build-page/workspaces/chatFiles";
import { registerNewChat } from "@/desktop/shell/DesktopLayout/build-page/workspaces/newChat";
import { ThreadComposer } from "@/desktop/shell/DesktopLayout/build-page/workspaces/ThreadComposer";
import { useSessionDraft } from "@/desktop/shell/DesktopLayout/build-page/workspaces/useSessionDraft";
import { stageWorkspacePrompt } from "@/desktop/shell/DesktopLayout/build-page/workspaces/workspaceSessionViewHelpers";
import { PageNote } from "./PageNote";
import { agentsPageName, pageWorkspaceId, type AgentsPage } from "./pageWorkspace";

const lines: Record<AgentsPage, string> = {
  browser: "They read the page you have open, and can use Misty for you.",
  files: "They know the folder you are in and what you selected, and can use Misty for you.",
};

/** The agents of a page before the first message, which starts a chat. */
export function NewPageChat({
  page,
  account,
  spaceId,
  onStarted,
}: {
  page: AgentsPage;
  account: string;
  spaceId?: string;
  onStarted(chat: string): void;
}) {
  const workspaceId = pageWorkspaceId(page, account);
  const { engine: usual, choices, ready, failed, retry } = useDefaultEngine();
  const [picked, setPicked] = useState("");
  const [draft, setDraft] = useSessionDraft("page-agents", workspaceId, "new");
  const { files, setFiles, composer: fileProps } = useChatFiles("page-agents", workspaceId, "new");
  const textareaRef = useRef<HTMLTextAreaElement | null>(null);

  const engines = choices.filter(({ id }) => hasChat(id));
  const engine =
    engines.find(({ id }) => id === picked) ??
    engines.find(({ id }) => id === usual?.id) ??
    engines[0];

  if (!ready || failed)
    return (
      <PaneLoading
        label="Looking for your agents"
        what="Agents"
        error={failed ? "Check your installed agents, then try again." : null}
        onRetry={retry}
      />
    );
  if (!engine)
    return (
      <EmptyState
        icon={Bot}
        title="Install an agent to begin"
        action={{ label: "Open Hub", onClick: () => requestOpenRoute("/hub") }}
      />
    );

  const submit = () => {
    const words = wordsFor(draft, files);
    if (!words) return;
    const chat = registerNewChat({
      account,
      workspaceId,
      workspaceName: agentsPageName[page],
      agentName: engine.name,
      engine: engine.id,
      spaceId,
      working: true,
    });
    stageWorkspacePrompt(chat, words, filesToSend(files));
    setDraft("");
    setFiles([]);
    onStarted(chat);
  };

  const logo = <AgentLogo agent={engine.id} name={engine.name} />;
  const rows = (
    <MenuRadioGroup value={engine.id} onValueChange={setPicked}>
      {engines.map(({ id, name }) => (
        <MenuRadioItem
          key={id}
          value={id}
          icon={<AgentLogo agent={id} name={name} />}
          label={name}
        />
      ))}
    </MenuRadioGroup>
  );
  const items: ActionBarItem[] =
    engines.length > 1
      ? [
          {
            id: "agent",
            icon: logo,
            label: engine.name,
            priority: 10,
            shrink: true,
            menu: rows,
            render: (mode) => (
              <DropdownMenu>
                <MenuTrigger label={engine.name} icon={logo} iconOnly={mode === "icon"} />
                <DropdownMenuContent align="start">{rows}</DropdownMenuContent>
              </DropdownMenu>
            ),
          },
        ]
      : [];

  return (
    <div className="flex min-h-0 min-w-0 flex-1 flex-col">
      <div className="flex min-h-0 flex-1 overflow-y-auto">
        <EmptyState icon={Bot} title="Ask about this page" line={lines[page]} />
      </div>
      <ComposerDock column>
        <PageNote page={page} />
        <ThreadComposer
          value={draft}
          setDraft={setDraft}
          {...fileProps}
          working={false}
          usage={{ conversationId: "", engine: engine.id }}
          textareaRef={textareaRef}
          onSubmit={submit}
          items={items}
          placeholder="Ask about this page…"
        />
      </ComposerDock>
    </div>
  );
}
