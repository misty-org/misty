import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { notify } from "@misty-ui/desktop";
import type {
  ChatCommand,
  GoalCommand,
  ListedCommand,
} from "@misty/work/composer/chatCommands";
import type { BuiltInSlashCommand } from "@misty/work/composer/slashCommands";
import type { GlobalAiMessage } from "@misty/work/conversation/conversationTypes";
import { chatCommandList, readChatCommand } from "@/features/agents/engineCatalog";
import { goalSource, runGoalCommand } from "@/features/agents/transcript";
import { startVoiceCall } from "@/features/agents/voiceCalls";
import {
  updateBuildThread,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { errorText } from "@/shared/lib/format";
import { openLoopDialog, runLoopCommand } from "./chatLoop";

const longestTitle = 200;

const tell = (message: string) => notify({ message });

function rename(scope: string, thread: BuildThread, title: string) {
  const { title: before, customTitle } = thread;
  updateBuildThread(
    scope,
    thread.id,
    { title: title.slice(0, longestTitle), customTitle: true },
    false,
  );
  notify({
    message: "Chat renamed",
    action: {
      label: "Undo",
      onSelect: () => updateBuildThread(scope, thread.id, { title: before, customTitle }, false),
    },
  });
}

/** The last thing the person asked here, so it can be asked again. */
const lastAsked = (messages: readonly GlobalAiMessage[] | undefined) =>
  messages?.findLast(
    ({ role, source, author }) => role === "user" && !source && author?.mine !== false,
  )?.content;

interface ChatCommandsInput {
  scope: string;
  thread: BuildThread;
  engine?: string;
  /** The chat's computer, when that isn't this one. */
  hostId?: string;
  messages?: readonly GlobalAiMessage[];
  working: boolean;
  /** Whether the chat can take a message now. */
  canSend: boolean;
  setDraft(value: string | ((current: string) => string)): void;
  /** Sends a message as the person's own. It waits in the queue while the agent works. */
  send(text: string): void;
  stop(): void;
  /** Opens what sets up one of these for this chat. */
  openDialog(name: "role" | "autobuild" | "debate"): void;
  /** Starts a swarm here or shows the chat's own. Nothing when it can't have one now. */
  openSwarm?: () => void;
}

/** Does one command. It says false when its words stay in the box. */
function act(chat: ChatCommandsInput, command: ChatCommand, typed: string): boolean {
  const { scope, thread, engine, hostId, messages, working, canSend, setDraft, send, stop } = chat;
  const id = thread.id;
  const restore = (worked: boolean) => {
    if (!worked) setDraft((current) => current || typed);
  };
  if (command.name === "rename") {
    if (command.title) rename(scope, thread, command.title);
    else tell("Write the new name after /rename.");
    return Boolean(command.title);
  }
  if (command.name === "stop") {
    if (working) stop();
    else tell("Nothing is running.");
    return true;
  }
  if (command.name === "loop" && command.loop.kind === "open") {
    openLoopDialog(id, command.loop.prompt);
    return true;
  }
  if (command.name === "open") {
    const { screen } = command;
    if (screen === "call") startVoiceCall(id);
    else if (screen !== "swarm") chat.openDialog(screen);
    else if (chat.openSwarm) chat.openSwarm();
    else tell("This chat can’t have a swarm right now.");
    return true;
  }
  if (!engine || !canSend) {
    tell("This chat can’t take a message right now.");
    return false;
  }
  switch (command.name) {
    case "goal":
      void runGoalCommand(id, goalSource(id, engine, hostId), command.goal, send).then(restore);
      return true;
    case "loop":
      void runLoopCommand(id, hostId, command.loop, send).then(restore);
      return true;
    case "retry": {
      const asked = lastAsked(messages);
      if (working) tell("Stop the agent first, then try again.");
      else if (!asked) tell("There is nothing to try again yet.");
      else send(asked);
      return true;
    }
    case "tell":
      if (command.text === "/compact" && !messages?.length)
        tell("There is nothing to shorten yet.");
      else send(command.text);
      return true;
  }
}

/**
 * The commands of a Build chat's message box. `builtIn` lists them in its menu, and `run` does one
 * that was sent as a message: it says false when the message is for the agent.
 */
export function useChatCommands(input: ChatCommandsInput): {
  builtIn: BuiltInSlashCommand[];
  run(text: string): Promise<boolean>;
} {
  // The menu keeps its place while an agent writes, so its commands stay the same between renders.
  const latest = useRef(input);
  useLayoutEffect(() => {
    latest.current = input;
  });
  const { engine = "", messages, working } = input;
  const started = Boolean(messages?.length);
  const canSwarm = Boolean(input.openSwarm);
  const canRetry = !working && Boolean(lastAsked(messages));
  const [listed, setListed] = useState<ListedCommand[]>([]);
  useEffect(() => {
    let current = true;
    void chatCommandList(engine).then((commands) => current && setListed(commands));
    return () => {
      current = false;
    };
  }, [engine]);

  return useMemo(() => {
    const available: Record<string, boolean> = {
      swarm: canSwarm,
      retry: canRetry,
      stop: working,
      compact: started,
    };
    const read = (text: string) => readChatCommand(text, latest.current.engine ?? "");
    const picked: Record<string, (rest?: string) => void> = {
      goal: (rest) => {
        const goal: GoalCommand = rest ? { kind: "set", objective: rest } : { kind: "open" };
        if (act(latest.current, { name: "goal", goal }, rest ?? "") && rest)
          latest.current.setDraft("");
      },
      loop: (rest) => {
        const { thread, setDraft } = latest.current;
        openLoopDialog(thread.id, rest, () =>
          setDraft((current) => (rest && current.trim() === rest ? "" : current)),
        );
      },
    };
    const pick = (name: string) => () =>
      void read(`/${name}`).then(
        (command) => command && act(latest.current, command, ""),
        (cause: unknown) => tell(errorText(cause)),
      );
    return {
      async run(text) {
        try {
          const command = await read(text);
          if (!command) return false;
          if (act(latest.current, command, text)) latest.current.setDraft("");
        } catch (cause) {
          // It stays in the box, as nobody knows whether it was for the agent.
          tell(errorText(cause));
        }
        return true;
      },
      builtIn: listed.map(({ name, about, needsWords, doneBy }) => ({
        name,
        description: about,
        available: available[name],
        besidesAgents: doneBy !== "agent",
        ...(needsWords
          ? { insert: `/${name} `, promptStartOnly: true }
          : { run: picked[name] ?? pick(name) }),
      })),
    };
  }, [canRetry, canSwarm, listed, started, working]);
}
