import { useCallback, useEffect } from "react";
import { create } from "zustand";
import { notify } from "@misty-ui/desktop";
import { disk, type DiskAccess } from "@/features/file-access";
import { messageOf } from "@/features/file-manager/format";

export type DiskGrant =
  { status: "checking" } | { status: "failed"; message: string } | { status: DiskAccess };

// Shared, so turning access off in Settings closes the page that is already open.
export const useGrantStore = create<{ grant: DiskGrant; asking: boolean }>(() => ({
  grant: { status: "checking" },
  asking: false,
}));

export const useDiskAccess = () => useGrantStore((store) => store.grant.status);

const show = (grant: DiskGrant) => useGrantStore.setState({ grant });
const known = () => {
  const { status } = useGrantStore.getState().grant;
  return status !== "checking" && status !== "failed";
};

// A check that began before the person allowed or turned off access no longer says how it stands.
let changes = 0;

async function read() {
  const before = changes;
  try {
    const status = await disk.granted();
    if (before === changes) show({ status });
  } catch (cause) {
    if (before !== changes || known()) return;
    show({
      status: "failed",
      message: messageOf(cause, "Misty couldn't check its access to your files."),
    });
  }
}

const check = () => {
  show({ status: "checking" });
  void read();
};

async function change(work: () => Promise<DiskAccess>, failed: string) {
  changes += 1;
  useGrantStore.setState({ asking: true });
  try {
    show({ status: await work() });
  } catch (cause) {
    notify({ message: messageOf(cause, failed), tone: "error" });
  } finally {
    changes += 1;
    useGrantStore.setState({ asking: false });
  }
}

export function useDiskGrant() {
  const { grant, asking } = useGrantStore();
  useEffect(() => {
    if (known()) void read();
    else check();
    // Full Disk Access is given in System Settings, so look again on the way back.
    const back = () => void read();
    window.addEventListener("focus", back);
    return () => window.removeEventListener("focus", back);
  }, []);
  const ask = useCallback(
    () => void change(disk.grant, "Access couldn't be allowed. Try again."),
    [],
  );
  const revoke = useCallback(
    () =>
      void change(async () => {
        await disk.revokeGrant();
        return "off";
      }, "Access couldn't be turned off. Try again."),
    [],
  );
  return { grant, asking, check, ask, revoke };
}
