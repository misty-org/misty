import { useLayoutEffect, useMemo, useRef } from "react";
import { notify } from "@misty/ui";
import {
  parseChatCommand,
  pullRequestPrompt,
  type ChatCommand,
  type GoalCommand,
} from "@misty/work/composer/chat_commands";
import type { BuiltInSlashCommand } from "@misty/work/composer/slash_commands";
import type { GlobalAiMessage } from "@misty/work/conversation/conversation_types";
import { goalSource, runGoalCommand } from "@/features/agents/transcript";
import { startVoiceCall } from "@/features/agents/voice_calls";
import {
  updateBuildThread,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/build_threads";
import { openLoopDialog, runLoopCommand } from "./chat_loop";

const longestTitle = 200;

/** The agents that take `/compact` themselves. The others list it when they can. */
const compacts = new Set(["claude", "codex"]);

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
  if (command.name === "call") {
    startVoiceCall(id);
    return true;
  }
  if (command.name === "swarm") {
    if (chat.openSwarm) chat.openSwarm();
    else tell("This chat can’t have a swarm right now.");
    return true;
  }
  if (command.name === "role" || command.name === "autobuild" || command.name === "debate") {
    chat.openDialog(command.name);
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
    case "compact":
      if (messages?.length) send("/compact");
      else tell("There is nothing to shorten yet.");
      return true;
    case "pr":
      send(pullRequestPrompt(command.more));
      return true;
  }
}

/**
 * The commands of a Build chat's message box. `builtIn` lists them in its menu, and `run` does one
 * that was sent as a message: it says false when the message is for the agent.
 */
export function useChatCommands(input: ChatCommandsInput): {
  builtIn: BuiltInSlashCommand[];
  run(text: string): boolean;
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

  return useMemo(() => {
    const now = (command: ChatCommand) => () => void act(latest.current, command, "");
    return {
      run(text) {
        const command = parseChatCommand(text);
        if (!command || (command.name === "compact" && !compacts.has(engine))) return false;
        if (act(latest.current, command, text)) latest.current.setDraft("");
        return true;
      },
      builtIn: [
        {
          name: "goal",
          description: "Keep working until this is done",
          run: (rest) => {
            const goal: GoalCommand = rest ? { kind: "set", objective: rest } : { kind: "open" };
            if (act(latest.current, { name: "goal", goal }, rest ?? "") && rest)
              latest.current.setDraft("");
          },
        },
        {
          name: "loop",
          description: "Repeat a prompt, also with no window open",
          run: (rest) => {
            const { thread, setDraft } = latest.current;
            openLoopDialog(thread.id, rest, () =>
              setDraft((current) => (rest && current.trim() === rest ? "" : current)),
            );
          },
        },
        {
          name: "pr",
          description: "Commit, push this branch and open a pull request",
          run: now({ name: "pr", more: "" }),
        },
        {
          name: "swarm",
          description: "Split big work between several agents",
          available: canSwarm,
          run: now({ name: "swarm" }),
        },
        {
          name: "debate",
          description: "Have several agents argue a question and reach a verdict",
          run: now({ name: "debate" }),
        },
        {
          name: "autobuild",
          description: "Build, check against your list, and repeat until it all passes",
          run: now({ name: "autobuild" }),
        },
        {
          name: "role",
          description: "Turn this chat into a Bot or another chat’s worker",
          run: now({ name: "role" }),
        },
        {
          name: "call",
          description: "Talk with the agent out loud",
          run: now({ name: "call" }),
        },
        {
          name: "retry",
          description: "Ask the last thing again",
          available: canRetry,
          run: now({ name: "retry" }),
        },
        {
          name: "stop",
          description: "Stop the agent",
          available: working,
          run: now({ name: "stop" }),
        },
        {
          name: "compact",
          description: "Shorten the chat so far to free up room",
          available: started && compacts.has(engine),
          run: now({ name: "compact" }),
        },
        {
          name: "rename",
          description: "Give this chat another name",
          insert: "/rename ",
          promptStartOnly: true,
        },
      ],
    };
  }, [canRetry, canSwarm, engine, started, working]);
}
