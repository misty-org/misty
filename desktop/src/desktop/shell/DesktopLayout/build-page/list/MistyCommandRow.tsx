import { useEffect, useState } from "react";
import { Switch, notify } from "@misty-ui/desktop";
import { DesktopSettingsRow as SettingsRow } from "@/features/settings/desktop";
import { invoke } from "@/native/invoke";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { failureText } from "@/desktop/shell/DesktopLayout/build-page/worktrees";

interface MistyCommand {
  installed: boolean;
  path: string;
  taken: boolean;
  onPath: boolean;
  other?: string;
}

function about(command: MistyCommand): string {
  if (command.taken) return `${command.path} is something else, so Misty can't add its command.`;
  if (!command.installed) {
    return "Start, list, follow and resume your chats from a terminal. It works only for you, on this computer.";
  }
  if (command.other) {
    return `Added as ${command.path}, but your terminal finds ${command.other} first.`;
  }
  if (!command.onPath) {
    const folder = command.path.replace(/[\\/][^\\/]*$/, "");
    return `Added as ${command.path}. If your terminal doesn't find misty, add ${folder} to its PATH.`;
  }
  return "Added. Try misty list in a terminal.";
}

/** Adds the `misty` command to this computer, or takes it off again. */
export function MistyCommandRow() {
  const [command, setCommand] = useState<MistyCommand | null>(null);
  const [changing, setChanging] = useState(false);

  useEffect(() => {
    if (!hasTauriInternals()) return;
    let active = true;
    void invoke<MistyCommand>("misty_command_get")
      .then((found) => {
        if (active) setCommand(found);
      })
      .catch(() => undefined);
    return () => {
      active = false;
    };
  }, []);

  if (!command) return null;

  const change = async (installed: boolean) => {
    setChanging(true);
    try {
      setCommand(await invoke<MistyCommand>("misty_command_set", { installed }));
    } catch (reason) {
      notify({ tone: "error", message: failureText(reason) });
    } finally {
      setChanging(false);
    }
  };

  return (
    <SettingsRow label="Misty command" description={about(command)}>
      <Switch
        aria-label="Misty command"
        checked={command.installed}
        disabled={changing || command.taken}
        onCheckedChange={(on) => void change(on)}
      />
    </SettingsRow>
  );
}
