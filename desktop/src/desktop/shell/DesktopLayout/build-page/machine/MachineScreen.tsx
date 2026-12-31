import { useEffect, useRef, useState } from "react";
import { Circle, Hand, MonitorOff, Square } from "lucide-react";
import { Button, EmptyState, FramedBar, notify, Text } from "@misty-ui/desktop";
import {
  machinePicture,
  recordMachine,
  sendMachineInput,
  takeOverMachine,
  type MachineInput,
  type MachinePicture,
  type MachineState,
} from "@misty/work/build/machines";
import {
  isPaste,
  keyInput,
  screenPoint,
} from "@/desktop/shell/DesktopLayout/bots/botComputerKeys";
import { MachineRecordings } from "./MachineRecordings";
import { tellFailure, useMachineAction, useMachineRead, type MachineChat } from "./useMachine";

/** A press that moves less than this is a click. */
const DRAG = 6;
/** Another computer takes at most 12 KB in one request, so a long paste goes over in parts. */
const PASTE = 2_000;

/** The picture as a screen the owner uses. Everything goes over in the order it was done. */
function LiveScreen({ chat, picture }: { chat: MachineChat; picture: MachinePicture }) {
  const { conversation, host: computer } = chat;
  const screen = useRef<HTMLImageElement>(null);
  const from = useRef<[number, number] | null>(null);
  const last = useRef<Promise<unknown>>(Promise.resolve());
  const wheel = useRef(0);
  const send = (input: MachineInput) => {
    last.current = last.current
      .then(() => sendMachineInput({ conversation, input }, computer))
      .catch(tellFailure);
  };
  const point = (event: { clientX: number; clientY: number }) =>
    screenPoint(event, screen.current!.getBoundingClientRect(), picture);

  useEffect(() => screen.current?.focus(), []);

  return (
    <img
      ref={screen}
      role="application"
      tabIndex={0}
      draggable={false}
      src={`data:${picture.type};base64,${picture.data}`}
      alt="The screen of this chat’s computer. Click and type in it."
      className="w-full touch-none rounded-md outline-none select-none"
      onContextMenu={(event) => event.preventDefault()}
      onPointerDown={(event) => {
        event.currentTarget.focus();
        event.currentTarget.setPointerCapture(event.pointerId);
        from.current = point(event);
      }}
      onPointerCancel={() => {
        from.current = null;
      }}
      onPointerUp={(event) => {
        const start = from.current;
        from.current = null;
        if (!start) return;
        const end = point(event);
        if (event.button === 0 && Math.hypot(end[0] - start[0], end[1] - start[1]) > DRAG)
          send({ kind: "drag", from: start, to: end });
        else
          send({
            kind: "click",
            x: end[0],
            y: end[1],
            right: event.button === 2,
          });
      }}
      onWheel={(event) => {
        wheel.current += event.deltaY;
        const steps = Math.trunc(wheel.current / 60);
        if (!steps) return;
        wheel.current -= steps * 60;
        const [x, y] = point(event);
        send({ kind: "scroll", x, y, steps });
      }}
      onPaste={(event) => {
        event.preventDefault();
        const letters = [...event.clipboardData.getData("text/plain")];
        for (let at = 0; at < letters.length; at += PASTE)
          send({ kind: "text", text: letters.slice(at, at + PASTE).join("") });
      }}
      onKeyDown={(event) => {
        if (event.nativeEvent.isComposing || isPaste(event)) return;
        const input = keyInput(event);
        if (!input) return;
        event.preventDefault();
        event.stopPropagation();
        send(input);
      }}
    />
  );
}

/** The screen of a chat's computer: watch it, take over, and record what happens on it. */
export function MachineScreen({
  chat,
  state,
  live,
  put,
}: {
  chat: MachineChat;
  state: MachineState;
  /** It is on screen. Nothing is asked for a picture nobody sees. */
  live: boolean;
  put(state: MachineState): void;
}) {
  const { conversation, host } = chat;
  const on = state.stage === "running" || state.stage === "setting_up";
  const { data } = useMachineRead(
    live && on ? `picture ${host} ${conversation}` : null,
    () => machinePicture({ conversation }, host),
    host ? 2_000 : 1_000,
    { host },
  );
  const picture = on ? (data?.picture ?? null) : null;

  const [mine, setMine] = useState(false);
  const [recorded, setRecorded] = useState(0);
  const { busy, run } = useMachineAction();
  const here = useRef(true);
  useEffect(() => {
    here.current = true;
    return () => {
      here.current = false;
    };
  }, []);

  // Leaving the screen gives it back, so the agent never stays paused behind a closed tool.
  useEffect(() => {
    if (!mine) return;
    return () => void takeOverMachine({ conversation, on: false }, host).catch(() => undefined);
  }, [conversation, host, mine]);
  useEffect(() => {
    if (!on || !live) setMine(false);
  }, [live, on]);

  const takeOver = async () => {
    const next = await run(() => takeOverMachine({ conversation, on: true }, host));
    if (!next) return;
    // The tool was closed while this was on its way.
    if (!here.current)
      return void takeOverMachine({ conversation, on: false }, host).catch(() => undefined);
    put(next);
    setMine(true);
  };
  const record = async () => {
    const starting = !state.recording;
    const answer = await run(() => recordMachine({ conversation, on: starting }, host));
    if (!answer) return;
    put({ ...state, recording: starting });
    setRecorded((count) => count + 1);
    if (!starting) notify({ message: "The recording is in the list under the screen" });
  };

  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <FramedBar
        size="tools"
        aria-label="Screen"
        start={
          <Text size="meta" tone="muted">
            {mine
              ? "You have the mouse and keyboard, and the agent waits"
              : state.taken_over
                ? "Someone has the mouse and keyboard"
                : state.recording
                  ? "Recording its screen"
                  : "You are watching"}
          </Text>
        }
      >
        <Button
          size="sm"
          variant="quiet"
          icon={state.recording ? Square : Circle}
          disabled={busy || (!picture && !state.recording)}
          onClick={() => void record()}
        >
          {state.recording ? "Stop recording" : "Record"}
        </Button>
        {mine ? (
          <Button size="sm" variant="primary" onClick={() => setMine(false)}>
            Give back
          </Button>
        ) : (
          <Button size="sm" icon={Hand} disabled={busy || !picture} onClick={() => void takeOver()}>
            Take over
          </Button>
        )}
      </FramedBar>
      <div className="grid min-h-0 flex-1 content-start gap-5 overflow-y-auto p-3">
        {!picture ? (
          <EmptyState
            inline
            icon={MonitorOff}
            title={on ? "Its screen isn’t ready yet" : "Its computer is off"}
          />
        ) : mine ? (
          <LiveScreen chat={chat} picture={picture} />
        ) : (
          <img
            src={`data:${picture.type};base64,${picture.data}`}
            alt="The screen of this chat’s computer"
            className="w-full rounded-md"
          />
        )}
        <MachineRecordings chat={chat} live={live} again={recorded} />
      </div>
    </div>
  );
}
