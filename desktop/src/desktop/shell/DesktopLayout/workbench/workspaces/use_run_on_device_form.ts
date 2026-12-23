import { useState } from "react";
import { notify } from "@misty/ui";
import { workOn } from "@misty/work/bots/delegations";
import { whereToRun } from "@misty/work/bots/run_on_device";
import type { BotRecord } from "@/features/sessions";
import { errorText } from "@/shared/lib/format";
import type { BotAuthorizedCatalog } from "./bot_catalog";
import { useBotControllerStore } from "./bot_controller";

export type RunOnDeviceForm = ReturnType<typeof useRunOnDeviceForm>;

/** What a Bot is to do on a device its owner picks; it outlives the panel it is written in. */
export function useRunOnDeviceForm(
  bot: BotRecord | undefined,
  catalog: BotAuthorizedCatalog | null,
) {
  const [opened, setOpened] = useState<Record<string, boolean>>({});
  const [writing, setWriting] = useState(false);
  const [prompt, setPrompt] = useState("");
  const [picked, setPicked] = useState<{ device?: string; workspace?: string }>({});
  const [starting, setStarting] = useState(false);

  const devices = (catalog?.devices ?? []).map((item) => ({ ...item, id: item.deviceId }));
  const place = whereToRun(
    devices,
    (catalog?.workspaces ?? []).map((item) => ({
      ...item,
      id: item.workspaceId,
      computerId: item.deviceId,
    })),
    picked,
  );
  const { device, workspace } = place;
  const ready = Boolean(bot && workspace && device?.online && prompt.trim());

  async function run() {
    if (!ready || !bot || !device || !workspace) return;
    setStarting(true);
    try {
      await useBotControllerStore
        .getState()
        .dispatchDelegation(
          workOn(bot, { computer: device, workspace, folder: workspace.folder }, prompt.trim()),
        );
      setPrompt("");
      setWriting(false);
    } catch (reason) {
      notify({ tone: "error", message: errorText(reason) });
    } finally {
      setStarting(false);
    }
  }

  return {
    ...place,
    devices,
    pickDevice: (id: string) => setPicked({ device: id }),
    pickWorkspace: (id: string) => setPicked({ device: device?.id, workspace: id }),
    opened,
    toggle: (id: string) => setOpened((now) => ({ ...now, [id]: !now[id] })),
    writing,
    setWriting,
    prompt,
    setPrompt,
    starting,
    ready,
    run,
  };
}
