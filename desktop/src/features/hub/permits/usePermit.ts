import { useState } from "react";
import { useCachedResource } from "@api/cache/cachedResource";
import { permitRead } from "@api/native/permit";
import { notify } from "@misty-ui/desktop";
import { errorText } from "@shared/lib/format";
import { hasTauriInternals } from "@shared/platform/tauri";

/** The person's permit on this computer, and a way to change it one thing at a time. */
export function usePermit() {
  const listing = useCachedResource(hasTauriInternals() ? "agents/permit" : null, permitRead);
  const [working, setWorking] = useState(false);
  const change = async (how: () => Promise<void>) => {
    if (working) return;
    setWorking(true);
    try {
      await how();
    } catch (reason) {
      notify({ message: errorText(reason), tone: "error" });
    } finally {
      await listing.reload().catch(() => undefined);
      setWorking(false);
    }
  };
  return {
    permit: listing.data,
    failed: Boolean(listing.error) && !listing.loading,
    reload: listing.reload,
    working,
    change,
  };
}
