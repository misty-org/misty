import { useEffect, useRef, useState } from "react";
import { Hand, MonitorOff } from "lucide-react";
import { Button, EmptyState, Text, notify } from "@misty-ui/desktop";
import type { StoredBotRecord } from "@features/agents/sessions";
import {
  botComputerPicture,
  sendToBotComputer,
  takeOverBotComputer,
  type BotComputerInput,
  type BotComputerPicture,
} from "@api/native/botComputer";
import { errorText } from "@shared/lib/format";
import { isPaste, keyInput, screenPoint } from "./botComputerKeys";

const tellFailure = (error: unknown) => notify({ tone: "error", message: errorText(error) });
/** A press that moves less than this is a click. */
const DRAG = 6;

/** The picture as a screen the owner uses. Everything goes over in the order it was done. */
function LiveScreen({
  botId,
  picture,
  name,
}: {
  botId: string;
  picture: BotComputerPicture;
  name: string;
}) {
  const host = useRef<HTMLImageElement>(null);
  const from = useRef<[number, number] | null>(null);
  const last = useRef<Promise<unknown>>(Promise.resolve());
  const wheel = useRef(0);
  const send = (input: BotComputerInput) => {
    last.current = last.current.then(() => sendToBotComputer(botId, input)).catch(tellFailure);
  };
  const point = (event: { clientX: number; clientY: number }) =>
    screenPoint(event, host.current!.getBoundingClientRect(), picture);

  useEffect(() => host.current?.focus(), []);

  return (
    <img
      ref={host}
      role="application"
      tabIndex={0}
      draggable={false}
      src={`data:${picture.type};base64,${picture.data}`}
      alt={`${name}’s screen. Click and type in it.`}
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
        else send({ kind: "click", x: end[0], y: end[1], right: event.button === 2 });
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
        const text = event.clipboardData.getData("text/plain");
        if (text) send({ kind: "text", text });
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

/** The screen of a Bot's own computer, to watch it or take over. */
export function BotComputerScreen({ bot }: { bot: StoredBotRecord }) {
  const { botId } = bot;
  const [picture, setPicture] = useState<BotComputerPicture | null>(null);
  const [mine, setMine] = useState(false);
  const [busy, setBusy] = useState(false);
  const shown = useRef(true);

  useEffect(() => {
    shown.current = true;
    return () => {
      shown.current = false;
    };
  }, []);

  useEffect(() => {
    let live = true;
    let asking = false;
    const look = () => {
      if (asking) return;
      asking = true;
      void botComputerPicture(botId)
        .then((next) => {
          if (!live) return;
          setPicture(next);
          // It was turned off, so there is nothing left to hold.
          if (!next) setMine(false);
        })
        .catch(() => undefined)
        .finally(() => {
          asking = false;
        });
    };
    look();
    const timer = window.setInterval(look, 1_000);
    return () => {
      live = false;
      window.clearInterval(timer);
    };
  }, [botId]);

  // Leaving the panel hands it back, so a Bot never stays paused behind a closed panel.
  useEffect(() => {
    if (!mine) return;
    return () => void takeOverBotComputer(botId, false).catch(() => undefined);
  }, [botId, mine]);

  const takeOver = async () => {
    setBusy(true);
    try {
      await takeOverBotComputer(botId, true);
      // The panel was closed while this was on its way.
      if (!shown.current) await takeOverBotComputer(botId, false);
      else setMine(true);
    } catch (error) {
      tellFailure(error);
    } finally {
      setBusy(false);
    }
  };

  if (!picture) return <EmptyState icon={MonitorOff} title={`${bot.name}’s computer is off`} />;
  return (
    <div className="flex min-h-0 flex-1 flex-col">
      <div className="flex items-center justify-between gap-2 p-3">
        <Text size="control" weight="medium">
          {mine ? "You have the mouse and keyboard" : "Its own computer"}
        </Text>
        {mine ? (
          <Button size="sm" variant="primary" onClick={() => setMine(false)}>
            Hand back
          </Button>
        ) : (
          <Button size="sm" icon={Hand} disabled={busy} onClick={() => void takeOver()}>
            Take over
          </Button>
        )}
      </div>
      <div className="min-h-0 flex-1 overflow-y-auto px-3 pb-3">
        {mine ? (
          <LiveScreen botId={botId} picture={picture} name={bot.name} />
        ) : (
          <img
            src={`data:${picture.type};base64,${picture.data}`}
            alt={`${bot.name}’s screen`}
            className="w-full rounded-md"
          />
        )}
      </div>
    </div>
  );
}
