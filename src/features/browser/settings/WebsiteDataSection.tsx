import { clearAPICache } from "@/api/cache/api_cache";
import { useAuth } from "@/features/account";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { browserLibrary } from "@/features/browser/library/native";
import { clearBrowsingData } from "@/features/browser/place/browsing_data";
import { confirmAction } from "@/shared/lib/confirm_action";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { Button, notify } from "@misty/ui";
import { useState } from "react";

export function WebsiteDataSection() {
  const { user } = useAuth();
  const native = hasTauriInternals();
  const [clearingBrowser, setClearingBrowser] = useState(false);
  const [clearingCache, setClearingCache] = useState(false);

  const clearBrowser = async () => {
    if (clearingBrowser) return;
    const confirmed = await confirmAction(
      "Clear all cookies and cached files from the built-in browser?",
      "Clear browser data",
    );
    if (!confirmed) return;
    setClearingBrowser(true);
    try {
      await clearBrowsingData(["cookies", "cache"]);
      await browserLibrary.clearWebsiteData({ kinds: ["cookies", "cache"], since: 0 });
      notify({ message: "Browser data cleared." });
    } catch {
      notify({ message: "Browser data couldn't be cleared. Try again.", tone: "error" });
    } finally {
      setClearingBrowser(false);
    }
  };

  const clearCache = async () => {
    if (clearingCache || !user?.id) return;
    setClearingCache(true);
    try {
      await clearAPICache(user.id);
      notify({ message: "Local cache cleared." });
    } catch {
      notify({ message: "Local cache couldn't be cleared. Try again.", tone: "error" });
    } finally {
      setClearingCache(false);
    }
  };

  return (
    <>
      {native ? (
        <Row
          label="Browser data"
          description="Clear cookies and cached files stored by the browser."
        >
          <Button
            variant="secondary"
            disabled={clearingBrowser}
            onClick={() => void clearBrowser()}
          >
            Clear data
          </Button>
        </Row>
      ) : null}
      {user?.id ? (
        <Row
          label="Local cache"
          description="Clear cached Spaces and account data kept on this device."
        >
          <Button variant="secondary" disabled={clearingCache} onClick={() => void clearCache()}>
            Clear cache
          </Button>
        </Row>
      ) : null}
    </>
  );
}
