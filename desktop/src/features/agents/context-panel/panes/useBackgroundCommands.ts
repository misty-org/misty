import { useState } from "react";
import { notify } from "@misty-ui/desktop";
import {
  backgroundCommandAction,
  backgroundCommandStart,
  type BackgroundCommandItem,
} from "@api/native/backgroundWork";
import { backgroundWorkErrorText } from "./tasksPaneFormat";

/** Starts and changes the commands that run behind a chat. */
export function useBackgroundCommands({
  conversationId,
  folder,
  refresh,
  setBusyKey,
  onStarted,
}: {
  conversationId: string;
  folder: string;
  refresh(): Promise<void>;
  setBusyKey(key: string | null): void;
  onStarted(id: string): void;
}) {
  const [newCommand, setNewCommand] = useState("");
  const [startingCommand, setStartingCommand] = useState(false);

  const startCommand = async () => {
    const command = newCommand.trim();
    if (!command || !folder || startingCommand) return;
    setStartingCommand(true);
    try {
      const started = await backgroundCommandStart({
        conversationId,
        folder,
        command,
        monitor: true,
        notifyOnExit: true,
      });
      setNewCommand("");
      onStarted(started.id);
      await refresh();
    } catch (cause) {
      notify({
        tone: "error",
        message: backgroundWorkErrorText(cause, "Couldn't start command."),
      });
    } finally {
      setStartingCommand(false);
    }
  };

  const restartCommand = async (item: BackgroundCommandItem) => {
    setBusyKey(`restart:${item.id}`);
    try {
      await backgroundCommandAction({
        conversationId,
        id: item.id,
        action: "restart",
        folder: item.cwd || folder || undefined,
        command: item.command,
        label: item.label,
      });
      await refresh();
    } catch (cause) {
      notify({
        tone: "error",
        message: backgroundWorkErrorText(cause, "Couldn't restart command."),
      });
    } finally {
      setBusyKey(null);
    }
  };

  const deleteCommand = async (item: BackgroundCommandItem) => {
    setBusyKey(`delete:${item.id}`);
    try {
      await backgroundCommandAction({
        conversationId,
        id: item.id,
        action: "delete",
      });
      await refresh();
    } catch (cause) {
      notify({
        tone: "error",
        message: backgroundWorkErrorText(cause, "Couldn't delete command."),
      });
    } finally {
      setBusyKey(null);
    }
  };

  const toggleNotify = async (item: BackgroundCommandItem, field: "output" | "exit") => {
    try {
      await backgroundCommandAction({
        conversationId,
        id: item.id,
        action: "update_notify",
        notifyOnOutput: field === "output" ? !item.notifyOnOutput : item.notifyOnOutput,
        notifyOnExit: field === "exit" ? !item.notifyOnExit : item.notifyOnExit,
      });
      await refresh();
    } catch (cause) {
      notify({
        tone: "error",
        message: backgroundWorkErrorText(cause, "Couldn't update notification setting."),
      });
    }
  };

  return {
    newCommand,
    setNewCommand,
    startingCommand,
    startCommand,
    restartCommand,
    deleteCommand,
    toggleNotify,
  };
}
