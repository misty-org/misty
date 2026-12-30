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
async function followHyperlink(text: string, active: () => boolean, external = false) {
  if (!active() || !/^https?:\/\//i.test(text)) return;
  let target: string;
  try {
    target = new URL(normalizeExternalUrl(text)).href;
  } catch {
    return;
  }
  if ((await confirmAction(target, "Open this link in your browser?")) && active()) {
    if (external) openTerminalUrl(target, { external: true });
    else openTerminalUrl(target);
  }
}

/** Local PTYs only. */
export function localTerminalLinks(
  term: Terminal,
  cwd: string,
  mode: "legacy" | "shells",
  active: () => boolean,
): IDisposable[] {
  if (isMacPlatform() && mode !== "legacy") {
    // WebKit's default xterm window.open path bypasses Misty's desktop opener.
    term.options.linkHandler = {
      activate(event, text) {
        if (event.button !== 0 || event.ctrlKey || !holdsLinkModifier(event, true)) return;
        void followHyperlink(text, active, event.shiftKey);
      },
    };
  }
  const providers: IDisposable[] = [];
  if (cwd) {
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
        onActivateExternal: (url) => {
          if (mode === "legacy" || active()) openTerminalUrl(url, { external: true });
        },
        localPorts: true,
      }),
    ),
  );
  return providers;
}
