import { useInRouterContext, useNavigate } from "react-router-dom";
import { ArrowLeft, ArrowRight, RefreshCw } from "lucide-react";
import { useShortcutHandler } from "@/features/shortcuts";
import { useFocusedPageTravel, useFocusedPaneHistory } from "@/features/app-windows";
import { IconButton } from "@misty-ui/desktop";
import { requestRendererReload } from "@/desktop/shell/DesktopLayout/startup/rendererReload";

function NavButtons(props: {
  canBack: boolean;
  canForward: boolean;
  onBack: () => void;
  onForward: () => void;
}) {
  return (
    <div className="flex items-center gap-0.5" data-browser-toolbar data-sidebar>
      <IconButton label="Back" disabled={!props.canBack} onClick={props.onBack}>
        <ArrowLeft />
      </IconButton>
      <IconButton label="Forward" disabled={!props.canForward} onClick={props.onForward}>
        <ArrowRight />
      </IconButton>
      <IconButton label="Hard reload" onClick={() => void requestRendererReload()}>
        <RefreshCw />
      </IconButton>
    </div>
  );
}

function PageHistoryNav() {
  const navigate = useNavigate();
  // A page that keeps its own place, such as the folders of Files, goes through that instead.
  const own = useFocusedPageTravel();
  const pane = useFocusedPaneHistory();
  const { canBack, canForward } = own ?? pane;
  const travel = (delta: -1 | 1) => {
    if (own) {
      own.go(delta);
      return true;
    }
    const view = pane.go(delta);
    if (!view) return false;
    navigate(view.route, { replace: true });
    return true;
  };
  useShortcutHandler("navigation.back", () => canBack && travel(-1));
  useShortcutHandler("navigation.forward", () => canForward && travel(1));
  return (
    <NavButtons
      canBack={canBack}
      canForward={canForward}
      onBack={() => travel(-1)}
      onForward={() => travel(1)}
    />
  );
}

/** The window bar's back and forward. They always belong to the page that is open. */
export function SidebarNav() {
  const routed = useInRouterContext();
  return routed ? (
    <PageHistoryNav />
  ) : (
    <NavButtons canBack={false} canForward={false} onBack={() => {}} onForward={() => {}} />
  );
}
