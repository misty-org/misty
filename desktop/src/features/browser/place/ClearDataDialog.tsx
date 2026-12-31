import { useId, useState } from "react";
import {
  Button,
  Checkbox,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  notify,
  Text,
} from "@misty-ui/desktop";
import { allBrowsingData, clearBrowsingData, type BrowsingData } from "./browsingData";

const rows: Record<BrowsingData, { label: string; line: string }> = {
  history: { label: "History", line: "Every page you visited" },
  downloads: { label: "Download list", line: "The files themselves stay" },
  cookies: { label: "Cookies", line: "Signs you out of most sites" },
  cache: { label: "Cached files", line: "Some sites load slower the next time" },
};

/** Picks what to clear from the Browser. */
export function ClearDataDialog({ onClose }: { onClose(): void }) {
  const id = useId();
  const [picked, setPicked] = useState<BrowsingData[]>(["history", "cookies", "cache"]);
  const [clearing, setClearing] = useState(false);
  const clear = async () => {
    setClearing(true);
    try {
      await clearBrowsingData(picked);
      notify({ message: "Browsing data cleared." });
      onClose();
    } catch {
      notify({ message: "Some browsing data couldn't be cleared. Try again.", tone: "error" });
      setClearing(false);
    }
  };
  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent size="sm" aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>Clear browsing data</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="flex flex-col gap-3">
            {allBrowsingData.map((kind) => (
              <label key={kind} htmlFor={`${id}-${kind}`} className="flex items-start gap-3">
                <Checkbox
                  id={`${id}-${kind}`}
                  className="mt-0.5"
                  checked={picked.includes(kind)}
                  onCheckedChange={(on) =>
                    setPicked((current) =>
                      on === true ? [...current, kind] : current.filter((item) => item !== kind),
                    )
                  }
                />
                <span className="flex min-w-0 flex-col">
                  <Text size="control">{rows[kind].label}</Text>
                  <Text size="caption" tone="muted">
                    {rows[kind].line}
                  </Text>
                </span>
              </label>
            ))}
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button
            variant="danger"
            disabled={clearing || !picked.length}
            onClick={() => void clear()}
          >
            Clear
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
