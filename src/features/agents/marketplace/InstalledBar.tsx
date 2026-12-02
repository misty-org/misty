import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { FramedBar, IconButton, notify } from "@misty/ui";
import { refreshRegistry } from "@/native/registry";
import { failureText } from "./explore_index";

export function InstalledBar({ onChecked }: { onChecked: () => void }) {
  const [checking, setChecking] = useState(false);
  const check = async () => {
    setChecking(true);
    try {
      await refreshRegistry();
      onChecked();
    } catch (reason) {
      notify({ message: failureText(reason, "Couldn't check for updates."), tone: "error" });
    } finally {
      setChecking(false);
    }
  };
  return (
    <FramedBar>
      <IconButton label="Check for updates" disabled={checking} onClick={() => void check()}>
        <RefreshCw />
      </IconButton>
    </FramedBar>
  );
}
