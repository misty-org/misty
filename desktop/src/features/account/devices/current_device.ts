import { useEffect } from "react";
import { useSessionsStore } from "@/features/account/settings/sessions_store";

/** This computer's id among the account's devices. */
export function useCurrentDeviceId(): string | null {
  const known = useSessionsStore((state) => state.sessions !== null);
  const load = useSessionsStore((state) => state.load);
  useEffect(() => {
    if (!known) void load();
  }, [known, load]);
  return useSessionsStore((state) => state.sessions?.find((row) => row.current)?.device_id ?? null);
}
