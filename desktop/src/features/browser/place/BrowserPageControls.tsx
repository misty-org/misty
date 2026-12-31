import { Crosshair, MonitorSmartphone, PenTool } from "lucide-react";
import {
  DropdownMenu,
  DropdownMenuContent,
  IconButton,
  MenuItem,
  MenuTrigger,
} from "@misty-ui/desktop";
import type { WebTab } from "./browserTabs";
import {
  startElementPick,
  startPageAnnotation,
  stopElementPick,
  usePageAnnotate,
} from "./pageAnnotateStore";
import { toggleViewportBar, useTabViewport } from "./viewportStore";
import { useLivePage } from "./webPages";

/** Compact viewport & page-annotation actions shared by the Toolkit bar and Browser page bar. */
export function BrowserPageControls({ tab }: { tab?: WebTab }) {
  const page = useLivePage(tab?.id ?? null);
  const viewport = useTabViewport(tab);
  const picking = usePageAnnotate((state) => state.picking);
  const capturing = usePageAnnotate((state) => state.capturing);
  const live = Boolean(page.view) && !page.failure;
  const isPicking = Boolean(tab && picking?.tabId === tab.id);
  const viewportActive = viewport.barOpen || viewport.mode === "device";
  const privateTab = Boolean(tab?.private);

  return (
    <>
      <IconButton
        label="Responsive viewport"
        aria-pressed={viewportActive}
        disabled={!tab}
        onClick={() => tab && toggleViewportBar(tab.id)}
      >
        <MonitorSmartphone />
      </IconButton>
      {isPicking ? (
        <IconButton label="Stop picking element" aria-pressed={true} onClick={stopElementPick}>
          <Crosshair />
        </IconButton>
      ) : (
        <DropdownMenu>
          <MenuTrigger
            iconOnly
            icon={PenTool}
            label={privateTab ? "Private tabs can't be sent to chat" : "Point or draw on page"}
            disabled={!live || privateTab || capturing}
          />
          <DropdownMenuContent align="end">
            <MenuItem
              icon={Crosshair}
              label="Pick element"
              disabled={!live || privateTab}
              onSelect={() => void startElementPick(tab)}
            />
            <MenuItem
              icon={PenTool}
              label="Draw on page"
              disabled={!live || privateTab || capturing}
              onSelect={() => void startPageAnnotation(tab)}
            />
          </DropdownMenuContent>
        </DropdownMenu>
      )}
    </>
  );
}
