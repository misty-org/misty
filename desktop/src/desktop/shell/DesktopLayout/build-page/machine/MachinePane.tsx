import { useRef } from "react";
import { Ellipsis } from "lucide-react";
import {
  ChoiceGroup,
  DropdownMenu,
  DropdownMenuContent,
  ErrorState,
  FramedBar,
  MenuTrigger,
  Meter,
  PaneLoading,
  RowGroupSection,
  RowGroupStack,
  StateMark,
  Text,
} from "@misty-ui/desktop";
import type { MachineState } from "@misty/work/build/machines";
import type { BuildThread } from "@/desktop/shell/DesktopLayout/build-page/buildThreads";
import { LoadMachineImage } from "./LoadMachineImage";
import { MachineNotes } from "./MachineLine";
import { MachinePreviews } from "./MachinePreviews";
import { MachineProcesses } from "./MachineProcesses";
import { MachineRepositories } from "./MachineRepositories";
import { MachineScreen } from "./MachineScreen";
import { MachineSetup } from "./MachineSetup";
import { MachineTerminal } from "./MachineTerminal";
import { MachineUsage } from "./MachineUsage";
import { MachineVariables } from "./MachineVariables";
import { useMachinePart, type MachinePart } from "./machinePart";
import { downloadShare, sizeName, stageWords, toMillis } from "./machineWords";
import { useMachineChat, useMachineState, useOnScreen } from "./useMachine";
import { useMachineActions } from "./UseMachineActions";

const parts: { value: MachinePart; label: string }[] = [
  { value: "now", label: "Overview" },
  { value: "terminal", label: "Terminal" },
  { value: "screen", label: "Screen" },
  { value: "previews", label: "Previews" },
  { value: "setup", label: "Setup" },
];

const savedAt = new Intl.DateTimeFormat(undefined, { hour: "numeric", minute: "2-digit" });

function Now({ state }: { state: MachineState }) {
  const words = stageWords(state);
  return (
    <RowGroupSection title="Computer">
      <div className="grid gap-2 px-3 py-2">
        <div className="flex min-w-0 items-center gap-2">
          {words.mark ? <StateMark kind={words.mark} label={words.title} /> : null}
          <Text size="control" weight="medium" className="flex-1">
            {words.title}
          </Text>
          <Text size="meta" tone="muted">
            {sizeName[state.size]}
          </Text>
        </div>
        {words.line ? (
          <Text size="caption" tone="muted" wrap>
            {words.line}
          </Text>
        ) : null}
        {state.stage === "getting" && state.download_bytes ? (
          <Meter label="Downloaded" share={downloadShare(state)} progress />
        ) : null}
        {state.last_saved_at ? (
          <Text size="caption" tone="muted" wrap>
            {`Uncommitted work was last kept at ${savedAt.format(toMillis(state.last_saved_at))}.`}
          </Text>
        ) : null}
        <MachineNotes state={state} />
      </div>
    </RowGroupSection>
  );
}

/** Everything about a chat's own computer, in the Toolkit beside the chat. */
export function MachinePane({ scope, thread }: { scope: string; thread: BuildThread }) {
  const root = useRef<HTMLDivElement>(null);
  const seen = useOnScreen(root);
  const chat = useMachineChat(thread);
  const { data: state, error, put, refresh } = useMachineState(chat, seen);
  const { items, dialogs } = useMachineActions({ scope, thread, chat, state, put });
  const part = useMachinePart((current) => current.part);
  const on = state?.stage === "running" || state?.stage === "setting_up";

  const body = () => {
    if (chat.refused) return <ErrorState title={chat.refused} />;
    if (!state)
      return (
        <PaneLoading
          label="Asking its computer"
          what="its computer"
          error={error}
          onRetry={() => void refresh()}
        />
      );
    if (!state.available)
      return (
        <ErrorState
          title={`This chat’s computer can’t run on ${chat.hostName}`}
          line={state.reason}
        />
      );
    if (part === "terminal") return <MachineTerminal key={chat.conversation} chat={chat} on={on} />;
    if (part === "screen")
      return (
        <MachineScreen key={chat.conversation} chat={chat} state={state} live={seen} put={put} />
      );
    return (
      <div className="min-h-0 flex-1 overflow-y-auto p-3">
        {part === "previews" ? (
          <MachinePreviews chat={chat} live={seen} on={on} />
        ) : (
          <RowGroupStack>
            {part === "now" ? (
              <>
                <Now state={state} />
                <MachineUsage chat={chat} live={seen} />
                <MachineProcesses chat={chat} live={seen} />
                <MachineRepositories chat={chat} scope={scope} live={seen} />
              </>
            ) : (
              <>
                <MachineSetup chat={chat} scope={scope} live={seen} />
                <MachineVariables key={chat.folder} chat={chat} live={seen} />
                {import.meta.env.DEV && !chat.host ? <LoadMachineImage /> : null}
              </>
            )}
          </RowGroupStack>
        )}
      </div>
    );
  };

  return (
    <div ref={root} className="flex h-full min-h-0 min-w-0 flex-1 flex-col">
      <FramedBar
        size="tools"
        aria-label="Machine"
        start={
          <ChoiceGroup
            label="Part"
            size="sm"
            value={part}
            options={parts}
            onChange={(next) => useMachinePart.setState({ part: next })}
          />
        }
      >
        <DropdownMenu>
          <MenuTrigger iconOnly icon={Ellipsis} label="Computer actions" />
          <DropdownMenuContent align="end">{items}</DropdownMenuContent>
        </DropdownMenu>
      </FramedBar>
      {body()}
      {dialogs}
    </div>
  );
}
