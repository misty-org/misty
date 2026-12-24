import { lazy, Suspense, useEffect } from "react";
import { lazyPart } from "@/shared/lib/LazyPart";
import { useCallStore } from "@misty/work/calls/call_store";

const CallSession = lazy(() =>
  import("./CallSession").then((module) => ({ default: module.CallSession })),
);

const CallWindows = lazyPart(() => import("./CallView").then((module) => module.CallWindows));

export function CallHost() {
  const active = useCallStore((state) => state.active);
  const maxPeople = useCallStore((state) => state.config?.max_people ?? 8);

  useEffect(() => {
    useCallStore.getState().loadConfig();
  }, []);

  if (!active) return null;
  return (
    <>
      <Suspense fallback={null}>
        <CallSession key={active.room} call={active} maxPeople={maxPeople} />
      </Suspense>
      <CallWindows />
    </>
  );
}
