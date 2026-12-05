import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { IconButton, notify } from "@misty/ui";
import { refreshRegistry } from "@/native/registry";
import { failureText } from "./explore_index";

export function RefreshCatalogButton({ onRefreshed }: { onRefreshed?: () => void }) {
  const [refreshing, setRefreshing] = useState(false);
  const refresh = async () => {
    setRefreshing(true);
    try {
      await refreshRegistry();
      onRefreshed?.();
    } catch (reason) {
      notify({ message: failureText(reason, "Couldn't refresh the catalog."), tone: "error" });
    } finally {
      setRefreshing(false);
    }
  };
  return (
    <IconButton label="Refresh catalog" disabled={refreshing} onClick={() => void refresh()}>
      <RefreshCw />
    </IconButton>
  );
}
