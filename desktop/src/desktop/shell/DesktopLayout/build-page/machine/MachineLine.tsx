import { Ellipsis } from "lucide-react";
import {
  Button,
  Disclosure,
  DropdownMenu,
  DropdownMenuContent,
  MenuTrigger,
  Meter,
  StateMark,
  Surface,
  Text,
} from "@misty-ui/desktop";
import { setupInfo, type MachineState } from "@misty/work/build/machines";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { openMachineTool } from "./machinePart";
import { downloadShare, OWN_COMPUTER_LINE, sizeName, stageWords } from "./machineWords";
import { useMachineChat, useMachineRead, useMachineState } from "./useMachine";
import { useMachineActions } from "./UseMachineActions";

/** What went differently from what the owner chose: a bigger size, or files that didn't come back. */
export function MachineNotes({ state }: { state: MachineState }) {
  const { grew_from: from, missing } = state;
  return (
    <>
      {from ? (
        <Text size="caption" tone="muted" wrap>
          {`A command ran out of memory, so its computer moved up from ${sizeName[from].toLowerCase()} to ${sizeName[state.size].toLowerCase()}.`}
        </Text>
      ) : null}
      {missing.length ? (
        <Disclosure
          kind="row"
          title={
            missing.length === 1
              ? "One thing couldn’t be brought back"
              : `${missing.length} things couldn’t be brought back`
          }
        >
          <ul className="m-0 grid max-h-40 list-none gap-1 overflow-y-auto p-0">
            {missing.map((name) => (
              <li key={name}>
                <Text size="caption" tone="muted" wrap>
                  {name}
                </Text>
              </li>
            ))}
          </ul>
        </Disclosure>
      ) : null}
    </>
  );
}

/** What a chat's own computer is doing, above the message box. A chat without one draws nothing. */
export function MachineLine({ scope, thread }: { scope: string; thread: BuildThread }) {
  if (thread.worktreeMode !== "machine") return null;
  return <Line scope={scope} thread={thread} />;
}

function Line({ scope, thread }: { scope: string; thread: BuildThread }) {
  const chat = useMachineChat(thread);
  const { data: state, error, put, refresh } = useMachineState(chat, true);
  const { items, dialogs, start, busy } = useMachineActions({ scope, thread, chat, state, put });

  const { data: setup } = useMachineRead(
    chat.refused ? null : `setup ${chat.host} ${chat.folder}`,
    () => setupInfo(chat.folder, chat.host),
    15_000,
    chat,
  );
  const unread = Boolean(setup?.commands.length && !setup.approved);

  if (!state) {
    const problem = chat.refused || error;
    if (!problem) return null;
    return (
      <Surface
        tone="card"
        edge="hairline"
        radius="lg"
        className="mb-2 flex items-center justify-between gap-3 px-3 py-2"
      >
        <Text size="meta" tone="muted" wrap>
          {`Couldn’t reach its computer. ${problem}`}
        </Text>
        {chat.refused ? null : (
          <Button size="sm" onClick={() => void refresh()}>
            Try again
          </Button>
        )}
      </Surface>
    );
  }

  const words = state.available
    ? stageWords(state)
    : {
        mark: "failed" as const,
        title: "Its computer can’t run here",
        line: state.reason || "Its messages wait until it can.",
      };
  const failed = state.available && state.stage === "failed";
  return (
    <Surface tone="card" edge="hairline" radius="lg" className="mb-2 grid gap-1.5 px-3 py-2">
      <div className="flex min-w-0 items-center gap-2">
        {words.mark ? <StateMark kind={words.mark} label={words.title} /> : null}
        <div className="grid min-w-0 flex-1">
          <Text size="meta" weight="medium">
            {words.title}
          </Text>
          {words.line ? (
            <Text size="caption" tone="muted" wrap>
              {words.line}
            </Text>
          ) : null}
        </div>
        {failed ? (
          <Button size="sm" disabled={busy} onClick={() => void start()}>
            Try again
          </Button>
        ) : null}
        <Button size="sm" variant="quiet" onClick={() => openMachineTool("now")}>
          Open
        </Button>
        <DropdownMenu>
          <MenuTrigger iconOnly icon={Ellipsis} label="Computer actions" />
          <DropdownMenuContent align="end" side="top">
            {items}
          </DropdownMenuContent>
        </DropdownMenu>
      </div>
      {state.stage === "getting" && state.download_bytes ? (
        <Meter label="Downloaded" share={downloadShare(state)} progress />
      ) : null}
      {state.stage === "none" && !thread.started ? (
        <Text size="caption" tone="muted" wrap>
          {OWN_COMPUTER_LINE}
        </Text>
      ) : null}
      {unread ? (
        <div className="flex items-center justify-between gap-3">
          <Text size="caption" tone="muted" wrap>
            {`This folder’s setup commands run only after you allow them${chat.host ? ` on ${chat.hostName}` : ""}.`}
          </Text>
          <Button size="sm" onClick={() => openMachineTool("setup")}>
            Read them
          </Button>
        </div>
      ) : null}
      <MachineNotes state={state} />
      {dialogs}
    </Surface>
  );
}
