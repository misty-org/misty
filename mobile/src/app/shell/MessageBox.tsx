import { MessageComposer, type MessageComposerProps } from "@misty-ui/mobile";
import { useEffect, useRef, useState } from "react";
import { AppState } from "react-native";
import { reasonOf } from "@/state/reason";
import { usePhoneCall } from "@/state/callStore";
import { canDictate, dictate, type Dictation } from "../../../modules/dictation";

/** Puts what was said where the caret is, with a space where words would run together. */
export function insertSaid(text: string, at: number, said: string) {
  const [left, right] = [text.slice(0, at), text.slice(at)];
  return (
    left +
    (/[\p{L}\p{N}.,!?]$/u.test(left) ? " " : "") +
    said +
    (/^[\p{L}\p{N}]/u.test(right) ? " " : "") +
    right
  );
}

const longest = 5 * 60_000;

/** Waits out the moment in which Android still counts the app as away after its question about the microphone. */
const isAway = async () => {
  for (let tries = 0; tries < 10 && AppState.currentState === "background"; tries++)
    await new Promise((done) => setTimeout(done, 100));
  return AppState.currentState === "background";
};

/** The one dictation there can be: a phone has one microphone. */
let current: Dictation | undefined;

/** Every message box of the app: what is typed in it can also be said. */
export function MessageBox({
  value,
  onChangeText,
  onCaret,
  ...props
}: Omit<MessageComposerProps, "dictation">) {
  const [phase, setPhase] = useState<"idle" | "starting" | "listening" | "finishing">("idle");
  const [words, setWords] = useState("");
  const [problem, setProblem] = useState<string>();
  const inCall = usePhoneCall((state) => state.controls !== null);
  const caret = useRef<number>(undefined);
  const mine = useRef<Dictation>(undefined);
  const starting = useRef(false);
  const turn = useRef(0);
  // What is said goes into the text as it is by then, so nothing typed meanwhile is lost.
  const latest = useRef({ value, onChangeText });
  useEffect(() => {
    latest.current = { value, onChangeText };
  });
  const cancel = () => {
    turn.current++;
    starting.current = false;
    if (mine.current && current === mine.current) current = undefined;
    mine.current?.cancel();
    mine.current = undefined;
    setPhase("idle");
    setWords("");
  };
  useEffect(() => {
    // Nothing is listened to that the person can't see. While it starts, the question about the microphone may be what is in front.
    const away = AppState.addEventListener(
      "change",
      (state) => state === "background" && !starting.current && cancel(),
    );
    return () => {
      away.remove();
      cancel();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);
  const start = async () => {
    current?.cancel();
    current = undefined;
    const now = ++turn.current;
    setProblem(undefined);
    setWords("");
    setPhase("starting");
    starting.current = true;
    try {
      const made = await dictate(setWords, (said, wrong) => {
        if (turn.current !== now) return;
        current = mine.current = undefined;
        setPhase("idle");
        setWords("");
        setProblem(wrong);
        if (!said.trim()) return;
        const { value: text, onChangeText: write } = latest.current;
        write(insertSaid(text, Math.min(caret.current ?? text.length, text.length), said.trim()));
      });
      if (turn.current !== now) return made.cancel();
      current = mine.current = made;
      const away = await isAway();
      if (mine.current !== made) return;
      if (away) return cancel();
      setPhase("listening");
    } catch (error) {
      if (turn.current !== now) return;
      setPhase("idle");
      setProblem(reasonOf(error));
    } finally {
      if (turn.current === now) starting.current = false;
    }
  };
  const finish = () => {
    setPhase("finishing");
    mine.current?.finish();
  };
  // Nobody means to talk to it this long, so what was said by then is put in the text.
  useEffect(() => {
    if (phase !== "listening") return;
    const timer = setTimeout(finish, longest);
    return () => clearTimeout(timer);
  }, [phase]);
  return (
    <MessageComposer
      {...props}
      value={value}
      onChangeText={(next) => {
        setProblem(undefined);
        onChangeText(next);
      }}
      onCaret={(at, start) => {
        caret.current = at;
        onCaret?.(at, start);
      }}
      // A call has the microphone already.
      dictation={
        canDictate && !inCall
          ? {
              phase,
              words,
              problem,
              onToggle: phase === "listening" ? finish : () => void start(),
              onCancel: cancel,
            }
          : undefined
      }
    />
  );
}
