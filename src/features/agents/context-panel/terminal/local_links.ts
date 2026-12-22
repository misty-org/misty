import type { IDisposable, Terminal } from "@xterm/xterm";
import { confirmAction } from "@/shared/lib/confirm_action";
import { normalizeExternalUrl } from "@/shared/platform/open_external_link";
import {
  createPathLinkProvider,
  createUrlLinkProvider,
  holdsLinkModifier,
  isMacPlatform,
} from "./links";
import { openTerminalPath, openTerminalUrl } from "./open_target";

// OSC 8 links may hide the real destination behind an unrelated label.
// Show the canonical target, then recheck the viewer after the dialog closes.
async function followHyperlink(text: string, active: () => boolean) {
  if (!active() || !/^https?:\/\//i.test(text)) return;
  let target: string;
  try {
    target = new URL(normalizeExternalUrl(text)).href;
  } catch {
    return;
  }
  if ((await confirmAction(target, "Open this link in your browser?")) && active())
    openTerminalUrl(target);
}

/** Local PTYs only. Herdr owns mouse actions and Ctrl-click in its panes. */
export function localTerminalLinks(
  term: Terminal,
  cwd: string,
  mode: "legacy" | "terminal" | "shells",
  active: () => boolean,
): IDisposable[] {
  const herdr = mode === "terminal";
  const mac = isMacPlatform();
  if (herdr && !mac) return [];
  if (mac && mode !== "legacy") {
    // WebKit's default xterm window.open path bypasses Misty's desktop opener.
    term.options.linkHandler = {
      activate(event, text) {
        if (event.button !== 0 || event.ctrlKey || !holdsLinkModifier(event, true)) return;
        void followHyperlink(text, active);
      },
    };
  }
  const providers: IDisposable[] = [];
  if (!herdr && cwd) {
    providers.push(
      term.registerLinkProvider(
        createPathLinkProvider({
          term,
          cwd,
          onActivate: (target) => {
            if (mode === "legacy" || active()) openTerminalPath(target);
          },
        }),
      ),
    );
  }
  providers.push(
    term.registerLinkProvider(
      createUrlLinkProvider({
        term,
        onActivate: (url) => {
          if (mode === "legacy" || active()) openTerminalUrl(url);
        },
        herdr,
        localPorts: mode !== "legacy",
      }),
    ),
  );
  return providers;
}
