import "@fontsource-variable/inter/opsz.css";
import "./page.css";
import { Component, StrictMode, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { answer, tell, type Board, type Opening } from "./bridge";
import { followKeyboard } from "./keyboard";
import { hearRoom, joinBoard } from "./live";
import { PageBoard } from "./PageBoard";
import { WhiteboardBoard } from "./WhiteboardBoard";

const page = document.documentElement;
const board: { now?: Board } = {};

function look(dark: boolean, colors: Record<string, string>) {
  page.dataset.theme = dark ? "dark" : "light";
  page.style.colorScheme = dark ? "dark" : "light";
  for (const [name, value] of Object.entries(colors)) page.style.setProperty(name, value);
}

const failed = (problem: unknown) =>
  tell({ type: "failed", problem: problem instanceof Error ? problem.message : "This file couldn't be opened." });

class Guard extends Component<{ children: ReactNode }, { broken: boolean }> {
  override state = { broken: false };
  static getDerivedStateFromError = () => ({ broken: true });
  override componentDidCatch(problem: unknown) {
    failed(problem);
  }
  override render() {
    return this.state.broken ? null : this.props.children;
  }
}

let started = false;

window.misty = {
  async open(opening: Opening) {
    if (started) return;
    started = true;
    look(opening.dark, opening.colors);
    // It joins before anything is drawn, so what others changed is in it from the start.
    const live = opening.live ? await joinBoard(opening) : null;
    const Shown = opening.kind === "page" ? PageBoard : WhiteboardBoard;
    createRoot(document.getElementById("root")!).render(
      <StrictMode>
        <Guard>
          <Shown opening={live ? { ...opening, editable: opening.editable && live.editable } : opening} live={live} onBoard={(now) => void (board.now = now)} />
        </Guard>
      </StrictMode>,
    );
  },
  look,
  library: (library, icon) => board.now?.library?.(library, icon),
  answer,
  room: hearRoom,
  undo: () => board.now?.undo?.(),
  redo: () => board.now?.redo?.(),
  done() {
    (document.activeElement as HTMLElement | null)?.blur();
    // The caret stays where it was, and a table would keep its buttons over the words.
    page.dataset.reading = "";
    // Words being written on a whiteboard go into it once their field is left.
    window.setTimeout(() => {
      board.now?.send();
      tell({ type: "done" });
    }, 50);
  },
};

const isField = (target: EventTarget | null) =>
  target instanceof HTMLElement && (target.isContentEditable || /^(input|textarea)$/i.test(target.tagName));
let writing = 0;
const say = (on: boolean) => {
  window.clearTimeout(writing);
  // Moving from one field to the next leaves and arrives at once.
  writing = window.setTimeout(() => tell({ type: "writing", on }), 60);
};
document.addEventListener("pointerdown", () => delete page.dataset.reading, true);
document.addEventListener("focusin", (event) => isField(event.target) && say(true));
document.addEventListener("focusout", (event) => isField(event.target) && say(false));

// A link is opened by the app, never by this page.
document.addEventListener(
  "click",
  (event) => {
    const link = event.target instanceof Element ? event.target.closest("a[href]") : null;
    if (!link || link.closest(".ProseMirror")) return;
    event.preventDefault();
    tell({ type: "link", url: (link as HTMLAnchorElement).href });
  },
  true,
);

followKeyboard(document.getElementById("root")!, ".n-touch");
tell({ type: "ready" });
