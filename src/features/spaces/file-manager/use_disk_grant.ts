import { useCallback, useEffect, useState } from "react";
import { disk } from "@/features/files";
import { messageOf } from "./format";

export type DiskGrant =
  | { status: "checking" }
  | { status: "failed"; message: string }
  | { status: "off" | "system" | "on" | "declined" };

export function useDiskGrant() {
  const [grant, setGrant] = useState<DiskGrant>({ status: "checking" });
  const [asking, setAsking] = useState(false);

  const read = useCallback(
    () =>
      disk.granted().then(
        (status) => setGrant({ status }),
        (cause) =>
          setGrant({
            status: "failed",
            message: messageOf(cause, "Misty couldn't check its access to your files."),
          }),
      ),
    [],
  );
  const check = useCallback(() => {
    setGrant({ status: "checking" });
    void read();
  }, [read]);
  useEffect(check, [check]);

  const waiting = grant.status === "system";
  useEffect(() => {
    if (!waiting) return;
    const again = () => {
      if (document.visibilityState === "visible") void read();
    };
    window.addEventListener("focus", again);
    document.addEventListener("visibilitychange", again);
    return () => {
      window.removeEventListener("focus", again);
      document.removeEventListener("visibilitychange", again);
    };
  }, [waiting, read]);

  const ask = () => {
    setAsking(true);
    void disk
      .grant()
      .then(
        (status) => setGrant({ status: status === "off" ? "declined" : status }),
        () => setGrant({ status: "declined" }),
      )
      .finally(() => setAsking(false));
  };

  return { grant, asking, check, ask };
}
