import { BrowserReloadControl, IconButton } from "@misty-ui/desktop";
import { ArrowLeft, ArrowRight } from "lucide-react";

export function BrowserNavigationButtons(props: {
  pageId: string;
  onHardReload?(): void;
  canGoBack: boolean;
  canGoForward: boolean;
  showStop: boolean;
  reloadDisabled: boolean;
  onTravel(direction: -1 | 1): void;
  onStop?: () => void;
  onReload(): void;
}) {
  return (
    <>
      <IconButton label="Back" disabled={!props.canGoBack} onClick={() => props.onTravel(-1)}>
        <ArrowLeft />
      </IconButton>
      <IconButton label="Forward" disabled={!props.canGoForward} onClick={() => props.onTravel(1)}>
        <ArrowRight />
      </IconButton>
      <BrowserReloadControl
        key={props.pageId}
        showStop={props.showStop}
        disabled={props.reloadDisabled}
        onStop={props.onStop}
        onReload={props.onReload}
        onHardReload={props.onHardReload}
      />
    </>
  );
}
