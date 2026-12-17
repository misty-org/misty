import { Separator } from "@misty/ui";
import {
  createContext,
  useContext,
  useLayoutEffect,
  useRef,
  type ReactNode,
  type RefObject,
} from "react";
import { openLinkedHerdr } from "./mode_launch";

const Stage = createContext<RefObject<HTMLDivElement | null>>({ current: null });

export const useHerdrLaunchStage = () => useContext(Stage);

// A shell or paired picker stays mounted until the new client has opened.
// Fit against the destination, never the active split or the picker dialog.
export function HerdrLaunchFrame({
  children,
  picking,
  shells,
  portaled,
}: {
  children: ReactNode;
  picking: boolean;
  shells: boolean;
  portaled: boolean;
}) {
  const stage = useRef<HTMLDivElement>(null);
  const inline = picking || !portaled;
  return (
    <Stage.Provider value={stage}>
      <div className="relative flex h-full min-h-0 min-w-0 flex-1 flex-col overflow-hidden">
        {children}
        {(picking || shells) && (
          <div
            inert
            aria-hidden="true"
            data-misty-herdr=""
            data-herdr-portaled={!inline ? "" : undefined}
            className="pointer-events-none invisible absolute inset-0 flex flex-col overflow-hidden"
          >
            {inline && (
              <>
                {/* Same row and rule as the inline TerminalWorkspaceBar. */}
                <div className="h-10 shrink-0" />
                <Separator />
              </>
            )}
            <div
              ref={stage}
              data-herdr-stage=""
              data-herdr-measure=""
              className="relative min-h-0 min-w-0 flex-1 overflow-hidden"
            />
          </div>
        )}
      </div>
    </Stage.Provider>
  );
}

export function useOpenLinkedHerdr(scope: string, focusId?: string) {
  const stage = useHerdrLaunchStage();
  const focus = useRef(focusId);
  useLayoutEffect(() => {
    focus.current = focusId;
    return () => {
      focus.current = undefined;
    };
  }, [focusId]);
  return (folder: string) =>
    openLinkedHerdr(scope, folder, () => !!focusId && focus.current === focusId, stage.current);
}
