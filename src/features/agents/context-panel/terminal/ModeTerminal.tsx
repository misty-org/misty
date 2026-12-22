import { EmptyState, TerminalWorkspaceBar, type TerminalWorkspace } from "@misty/ui";
import { Terminal } from "lucide-react";
import { lazy, Suspense, type ReactNode } from "react";
import { usePairedSelection } from "./paired_selection";
import { useModeTerminalTabs } from "./mode_tabs";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  canChooseComputer,
  openLinkedTerminal,
  openScratchTerminal,
  openTerminalFolder,
} from "./mode_launch";
import { HerdrLaunchFrame } from "./HerdrLaunchFrame";
import { selectTerminalSurface, useTerminalSurface } from "./terminal_surface";
import { QuickCommandsButton, ShellQuickCommands } from "./ShellQuickCommands";
import { modeTerminalKey, useTerminalStore } from "./terminal_store";
import { LocalTerminals } from "./LocalTerminals";

const PairedTerminal = lazy(() => import("./PairedTerminal"));
export { useModeTerminalTabs, openLinkedTerminal, openScratchTerminal, openTerminalFolder };
interface ModeTerminalProps {
  scope: string;
  floating?: boolean;
  tuiOnly?: boolean;
  defaultView?: TerminalWorkspace;
  active?: boolean;
  titleSlot?: HTMLElement | null;
  workbenchAction?: ReactNode;
  workspaceTools?: ReactNode;
  workspaceHeader?: ReactNode;
}
export function ModeTerminal({
  scope,
  floating = false,
  tuiOnly = false,
  defaultView,
  active = true,
  workbenchAction,
  titleSlot,
  workspaceTools,
  workspaceHeader,
}: ModeTerminalProps) {
  if (!hasTauriInternals())
    return <EmptyState icon={Terminal} title="Open Misty on desktop to use a local terminal" />;
  return (
    <TerminalWorkspaceView
      key={scope}
      scope={scope}
      titleSlot={floating ? undefined : titleSlot}
      floating={floating}
      tuiOnly={tuiOnly}
      defaultView={defaultView}
      active={active}
      workbenchAction={floating ? undefined : workbenchAction}
      workspaceTools={floating ? undefined : workspaceTools}
      workspaceHeader={floating ? undefined : workspaceHeader}
    />
  );
}
function TerminalWorkspaceView({
  scope,
  floating,
  active,
  workbenchAction,
  titleSlot,
  workspaceTools,
  workspaceHeader,
}: ModeTerminalProps) {
  const { picking, setPicking, shell, setShell } = usePairedSelection(scope);
  const shells = useTerminalStore((state) =>
    Boolean(state.tabsByChat[modeTerminalKey(scope)]?.length),
  );
  const detached = useTerminalSurface((state) => state[scope]?.shellsDetached);
  const personal = !floating && canChooseComputer(scope);
  const choose = personal ? () => setPicking(true) : undefined;
  return (
    <HerdrLaunchFrame picking={picking} shells={!shell} portaled={!!titleSlot}>
      {(!shell || !personal) && (
        <ShellQuickCommands scope={scope} blocked={picking || !!detached}>
          <TerminalWorkspaceBar
            value="shells"
            hideViewSwitch
            choiceInTitle={floating}
            onChange={(next) => selectTerminalSurface(scope, next)}
            onChooseComputer={choose}
            workbenchAction={shells && !detached ? workbenchAction : undefined}
          >
            {workspaceHeader}
            {workspaceTools}
            <QuickCommandsButton />
          </TerminalWorkspaceBar>
          <LocalTerminals scope={scope} active={active} />
        </ShellQuickCommands>
      )}
      {personal && (picking || shell) ? (
        <Suspense fallback={null}>
          <PairedTerminal
            scope={scope}
            shell={shell}
            picking={picking}
            onPick={setPicking}
            onSelect={setShell}
          />
        </Suspense>
      ) : null}
    </HerdrLaunchFrame>
  );
}
