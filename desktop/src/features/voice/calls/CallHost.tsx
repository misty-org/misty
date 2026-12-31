import { lazy, Suspense, useEffect } from "react";
import { lazyPart } from "@/shared/lib/LazyPart";
import { useCallStore } from "@misty/work/calls/callStore";
import { CallRingOverlay, cancelOutgoingCallRing } from "./CallRingOverlay";

const CallSession = lazy(() =>
  import("./CallSession").then((module) => ({ default: module.CallSession })),
);

const CallWindows = lazyPart(() => import("./CallView").then((module) => module.CallWindows));

export function CallHost() {
  const active = useCallStore((state) => state.active);
  const maxPeople = useCallStore((state) => state.config?.max_people ?? 15);

  useEffect(() => {
    useCallStore.getState().loadConfig();
  }, []);

  useEffect(() => {
    if (!active) return;
    const { spaceId, channelId } = active.place;
    return () => {
      cancelOutgoingCallRing(spaceId, channelId);
    };
  }, [active]);

  return (
    <>
      <CallRingOverlay />
      {active ? (
        <>
          <Suspense fallback={null}>
            <CallSession key={active.room} call={active} maxPeople={maxPeople} />
          </Suspense>
          <CallWindows />
        </>
      ) : null}
    </>
  );
}
