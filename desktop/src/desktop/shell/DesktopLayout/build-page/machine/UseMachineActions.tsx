import { useState } from "react";
import { Moon, MoveRight, Play, Trash2, Undo2 } from "lucide-react";
import {
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  MenuSubmenu,
  notify,
  useConfirmDelete,
} from "@misty-ui/desktop";
import {
  chooseChatPlace,
  removeMachine,
  setMachineSize,
  sleepMachine,
  startMachine,
  type MachineSize,
  type MachineState,
} from "@misty/work/build/machines";
import {
  updateBuildThread,
  type BuildThread,
} from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { sizeName, sizeWords, TOO_BIG } from "./machineWords";
import { MoveChatDialog } from "./MoveChatDialog";
import { useMachineAction, useMachineSizes, type MachineChat } from "./useMachine";

const LISTED = 12;

function lossWords(missing: readonly string[]): string {
  if (!missing.length) return "Its files are in the chat’s folder. Programs that run in it stop.";
  const more = missing.length - LISTED;
  return `This isn’t in the chat’s folder and is lost for good: ${missing.slice(0, LISTED).join(", ")}${more > 0 ? `, and ${more} more` : ""}.`;
}

/** What the owner can do to a chat's computer: the same rows and dialogs wherever it is shown. */
export function useMachineActions({
  scope,
  thread,
  chat,
  state,
  put,
}: {
  scope: string;
  thread: BuildThread;
  chat: MachineChat;
  state: MachineState | undefined;
  put(state: MachineState): void;
}) {
  const { conversation, host } = chat;
  const { busy, run } = useMachineAction();
  const { confirm, dialog } = useConfirmDelete();
  const [moving, setMoving] = useState(false);
  const { data: sizes } = useMachineSizes(host, !chat.refused);

  const change = async (work: () => Promise<MachineState>) => {
    const next = await run(work);
    if (next) put(next);
  };
  const start = () => change(() => startMachine({ conversation }, host));
  const sleep = () => change(() => sleepMachine({ conversation }, host));
  const resize = async (size: MachineSize) => {
    const before = state?.size;
    const next = await run(() => setMachineSize({ conversation, size }, host));
    if (!next) return;
    put(next);
    notify({
      message: `Its computer is ${sizeName[next.size].toLowerCase()} now`,
      action: before
        ? {
            label: "Undo",
            onSelect: () => void change(() => setMachineSize({ conversation, size: before }, host)),
          }
        : undefined,
    });
  };

  /** Asks what would be lost, says so, and only then throws it away. */
  const throwAway = async (title: string, confirmLabel: string, after?: () => Promise<void>) => {
    const look = await run(() => removeMachine({ conversation, sure: false }, host));
    if (!look) return;
    await confirm({
      title,
      what: lossWords(look.missing),
      confirmLabel,
      onConfirm: async () => {
        // With nothing to lose it may be gone after the first question.
        const gone =
          look.stage === "none" ? look : await removeMachine({ conversation, sure: true }, host);
        put(gone);
        await after?.();
      },
    });
  };
  const remove = () => throwAway("Remove its computer?", "Remove");
  const ownCheckout = thread.checkoutPath !== thread.folderPath;
  const leave = () =>
    throwAway(
      ownCheckout ? "Run this chat in its worktree?" : "Run this chat in its folder?",
      "Remove its computer",
      async () => {
        const place = ownCheckout ? "worktree" : "folder";
        await chooseChatPlace(
          { conversation, folder: chat.folder, checkout: chat.checkout, place },
          host,
        );
        updateBuildThread(
          scope,
          thread.id,
          { worktreeMode: ownCheckout ? "worktree" : "local" },
          false,
        );
      },
    );

  const stage = state?.stage;
  const canStart = stage === "sleeping" || stage === "stopped" || stage === "failed";
  const canSleep = stage === "running" && !state?.setting_up;
  const made = Boolean(stage && stage !== "none");

  const items = (
    <>
      {canSleep ? (
        <MenuItem icon={Moon} label="Sleep" disabled={busy} onSelect={() => void sleep()} />
      ) : null}
      {canStart ? (
        <MenuItem icon={Play} label="Start" disabled={busy} onSelect={() => void start()} />
      ) : null}
      {sizes && state ? (
        <MenuSubmenu label="Size">
          <MenuRadioGroup
            value={state.size}
            onValueChange={(next) => void resize(next as MachineSize)}
          >
            {sizes.sizes.map((info) => (
              <MenuRadioItem
                key={info.size}
                value={info.size}
                label={sizeWords(info)}
                disabled={busy || !info.fits}
                reason={info.fits ? undefined : TOO_BIG}
              />
            ))}
          </MenuRadioGroup>
        </MenuSubmenu>
      ) : null}
      {thread.started ? (
        <>
          <MenuSeparator />
          <MenuItem
            icon={MoveRight}
            label="Move to another computer…"
            disabled={Boolean(host)}
            reason={host ? `Do this on ${chat.hostName}` : undefined}
            onSelect={() => setMoving(true)}
          />
          <MenuItem
            icon={Undo2}
            label={ownCheckout ? "Run in its worktree…" : "Run in its folder…"}
            disabled={busy}
            onSelect={() => void leave()}
          />
        </>
      ) : null}
      {made ? (
        <>
          <MenuSeparator />
          <MenuItem
            icon={Trash2}
            label="Remove its computer…"
            danger
            disabled={busy}
            onSelect={() => void remove()}
          />
        </>
      ) : null}
    </>
  );

  return {
    busy,
    start,
    items,
    dialogs: (
      <>
        {dialog}
        <MoveChatDialog
          scope={scope}
          thread={thread}
          open={moving}
          onClose={() => setMoving(false)}
        />
      </>
    ),
  };
}
