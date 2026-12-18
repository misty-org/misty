import { EmptyState, TerminalWorkspaceBar } from "@misty/ui";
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
import { HerdrTerminal } from "./HerdrTerminal";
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
  titleSlot?: HTMLElement | null;
  workbenchAction?: ReactNode;
}
export function ModeTerminal({
  scope,
  floating = false,
  tuiOnly = false,
  workbenchAction,
  titleSlot,
}: ModeTerminalProps) {
  if (!hasTauriInternals())
    return <EmptyState icon={Terminal} title="Open Misty on desktop to use a local terminal" />;
  return (
    <TerminalWorkspace
      key={scope}
      scope={scope}
      titleSlot={floating ? undefined : titleSlot}
      floating={floating}
      tuiOnly={tuiOnly}
      workbenchAction={floating ? undefined : workbenchAction}
    />
  );
}
function TerminalWorkspace({
  scope,
  floating,
  tuiOnly,
  workbenchAction,
  titleSlot,
}: ModeTerminalProps) {
  const storedView = useTerminalSurface((s) => s[scope]?.view ?? (floating ? "shells" : "herdr"));
  const view = tuiOnly ? "herdr" : storedView;
  const { picking, setPicking, shell, setShell } = usePairedSelection(scope);
  const shells = useTerminalStore((state) =>
    Boolean(state.tabsByChat[modeTerminalKey(scope)]?.length),
  );
  const detached = useTerminalSurface((state) => state[scope]?.shellsDetached);
  const personal = !floating && canChooseComputer(scope);
  const choose = personal ? () => setPicking(true) : undefined;
  return (
    <HerdrLaunchFrame picking={picking} shells={view === "shells" && !shell} portaled={!!titleSlot}>
      {(!shell || !personal) &&
        (view === "herdr" ? (
          <HerdrTerminal
            scope={scope}
            titleSlot={titleSlot}
            onChooseComputer={choose}
            floating={floating}
            tuiOnly={tuiOnly}
            workbenchAction={workbenchAction}
          />
        ) : (
          <ShellQuickCommands scope={scope} blocked={picking || !!detached}>
            <TerminalWorkspaceBar
              value={view}
              choiceInTitle={floating}
              onChange={(next) => selectTerminalSurface(scope, next)}
              onChooseComputer={choose}
              workbenchAction={shells && !detached ? workbenchAction : undefined}
            >
              <QuickCommandsButton />
            </TerminalWorkspaceBar>
            <LocalTerminals scope={scope} />
          </ShellQuickCommands>
        ))}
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
