import { loadXterm } from "@/shared/lib/terminal/xterm_loader";
import { hiddenPanel, observeTerminalVisibility, waitForLayout } from "./terminal_dom";
import {
  herdrGrid,
  herdrGridOptions,
  loadTerminalRenderer,
  measureTerminalFont,
  terminalGrid,
  type TerminalGrid,
  terminalTypography,
} from "./terminal_rendering";

export { pixelArgs } from "./terminal_rendering";

const unavailable = "Show or enlarge the terminal pane and try again.";

function visible(stage: HTMLElement) {
  if (
    !stage.isConnected ||
    (!stage.hasAttribute("data-herdr-measure") && stage.closest(hiddenPanel))
  )
    return false;
  const rect = stage.getClientRects()[0];
  return !!rect && rect.width > 0 && rect.height > 0;
}

// A cold view may have a ref before its panel has any cells. Never persist
// a guessed size in a new Herdr session. Allow a layout change to finish,
// but bound the lifetime of the probe even in a permanently hidden window.
function waitForStage<T>(stage: HTMLElement, read: () => T | undefined): Promise<T> {
  if (!stage.isConnected) return Promise.reject(new Error(unavailable));
  return new Promise<T>((resolve, reject) => {
    let done = false;
    const finish = (value?: T) => {
      done = true;
      clearTimeout(timer);
      visibility.dispose();
      observer.disconnect();
      if (value) resolve(value);
      else reject(new Error(unavailable));
    };
    const check = () => {
      if (done) return;
      if (!stage.isConnected) return finish();
      if (!visible(stage)) return;
      try {
        const value = read();
        if (value) finish(value);
      } catch {
        finish();
      }
    };
    const timer = window.setTimeout(() => finish(), 2000);
    const visibility = observeTerminalVisibility(stage, check);
    const observer = new ResizeObserver(check);
    observer.observe(stage);
    check();
  });
}

// Herdr reads the PTY size during its handshake. A later attach replays that
// screen without resizing it. Measure the actual xterm renderer in the stage
// before creating a client, including device-pixel rounding and loaded fonts.
export async function initialHerdrGrid(stage: HTMLElement | null): Promise<TerminalGrid> {
  if (!stage || !stage.isConnected) throw new Error(unavailable);
  if (!visible(stage)) await waitForStage(stage, () => true);
  const { fontFamily, fontSize } = terminalTypography(true);
  const [{ Terminal, FitAddon, WebglAddon }] = await Promise.all([
    loadXterm(),
    waitForLayout(fontFamily, fontSize),
  ]);
  if (!visible(stage)) await waitForStage(stage, () => true);

  const probe = stage.ownerDocument.createElement("div");
  probe.className = "absolute inset-0 invisible overflow-hidden";
  probe.inert = true;
  const term = new Terminal({
    ...herdrGridOptions(),
    ...terminalTypography(true),
    allowProposedApi: true,
    disableStdin: true,
  });
  try {
    stage.appendChild(probe);
    const fit = new FitAddon();
    term.loadAddon(fit);
    term.open(probe);
    loadTerminalRenderer(term, WebglAddon);
    const grid =
      herdrGrid(fit) ??
      (await waitForStage(stage, () => {
        measureTerminalFont(term);
        return herdrGrid(fit);
      }));
    if (!visible(stage)) throw new Error(unavailable);
    term.resize(grid.cols, grid.rows);
    return terminalGrid(term, true);
  } finally {
    term.dispose();
    probe.remove();
  }
}
