import type { Held } from "@misty/core/keys/heldKeys";
import { useEffect, useImperativeHandle, useRef, useState, type Ref } from "react";
import { useColorScheme, useWindowDimensions } from "react-native";
import { PackedPage, useAppColors, type PackedPageHandle } from "@/app/shell/PackedPage";
import page from "../../../../assets/terminal/terminal.html";
import type { TerminalPage, TerminalTold } from "../../../../web/terminal/src/bridge";

export type TerminalViewHandle = Omit<TerminalPage, "open" | "look" | "write"> & { write(bytes: Uint8Array, reset: boolean): void };

function base64(bytes: Uint8Array) {
  let letters = "";
  for (let at = 0; at < bytes.length; at += 0x2000) letters += String.fromCharCode(...bytes.subarray(at, at + 0x2000));
  return btoa(letters);
}

/** A terminal's screen, drawn by the desktop's own terminal on a page packed into the app. It is only a screen: what runs is elsewhere. */
export function TerminalView({
  ref,
  busy,
  onOpened,
  onEnded,
  onInput,
  onSize,
  onHeld,
  onText,
  onProblem,
}: {
  ref: Ref<TerminalViewHandle>;
  busy: boolean;
  onOpened: () => void;
  onEnded: () => void;
  onInput: (data: string) => void;
  onSize: (size: { cols: number; rows: number }) => void;
  /** What is still held on the key bar after a key. */
  onHeld: (held: Held) => void;
  onText: (text: string) => void;
  onProblem: (error: Error) => void;
}) {
  const dark = useColorScheme() !== "light";
  const colors = useAppColors();
  // A shell needs columns, so its text grows less than the rest.
  const size = Math.round(Math.min(12 * useWindowDimensions().fontScale, 20) * 2) / 2;
  const web = useRef<PackedPageHandle>(null);
  const [shown, setShown] = useState(false);
  const run = (what: keyof TerminalPage, ...values: unknown[]) => web.current?.run(what, ...values);
  useImperativeHandle(
    ref,
    () => ({
      write: (bytes, reset) => run("write", base64(bytes), reset),
      key: (key) => run("key", key),
      hold: (held) => run("hold", held),
      type: (text) => run("type", text),
      paste: (text) => run("paste", text),
      focus: (on) => run("focus", on),
      read: () => run("read"),
    }),
    [],
  );
  useEffect(() => {
    if (shown) run("look", { dark, colors, size });
  }, [colors, dark, shown, size]);
  return (
    <PackedPage<TerminalTold>
      ref={web}
      page={page}
      shown={shown && !busy}
      onHear={(told) => {
        switch (told.type) {
          case "ready":
            return run("open", { dark, colors, size });
          case "opened":
            setShown(true);
            return onOpened();
          case "failed":
            return onProblem(new Error(told.problem));
          case "typing":
            return web.current?.type();
          case "input":
            return onInput(told.data);
          case "size":
            return onSize({ cols: told.cols, rows: told.rows });
          case "held":
            return onHeld(told.held);
          case "text":
            return onText(told.text);
        }
      }}
      onEnded={() => {
        setShown(false);
        onEnded();
      }}
      onProblem={onProblem}
    />
  );
}
