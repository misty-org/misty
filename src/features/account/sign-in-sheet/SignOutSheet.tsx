import { invoke } from "@tauri-apps/api/core";
import { reportSystemError } from "@/shared/platform/system_errors";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { setBrowserWebviewsSuspended } from "@/features/app-windows";
import {
  Button,
  Checkbox,
  Dialog,
  DialogContent,
  DialogDescription,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Label,
  Text,
} from "@misty/ui";
import { useEffect, useId, useState } from "react";
import { create } from "zustand";
import { useAuth } from "@/features/account/AuthContext";

const useSignOutSheetStore = create<{ open: boolean }>(() => ({ open: false }));

interface HostGoing {
  runs: number;
  turns: number;
  terminals: number;
}

export function signOutStopsLine(going: HostGoing | null): string {
  if (!going) return "";
  const working = going.runs + going.turns;
  const agents = working === 1 ? "1 agent is working" : `${working} agents are working`;
  const shells =
    going.terminals === 1 ? "1 terminal is open" : `${going.terminals} terminals are open`;
  if (working > 0 && going.terminals > 0) return `${agents} and ${shells}. Signing out stops them.`;
  if (working > 0) return `${agents}. Signing out stops ${working === 1 ? "it" : "them"}.`;
  if (going.terminals > 0)
    return `${shells}. Signing out closes ${going.terminals === 1 ? "it" : "them"}.`;
  return "";
}

export function openSignOutSheet() {
  useSignOutSheetStore.setState({ open: true });
}

export function SignOutSheet() {
  const open = useSignOutSheetStore((state) => state.open);
  const { logout } = useAuth();
  const [removeData, setRemoveData] = useState(false);
  const [going, setGoing] = useState<HostGoing | null>(null);
  const removeDataId = useId();

  useEffect(() => {
    setGoing(null);
    if (!open || !hasTauriInternals()) return;
    let live = true;
    void invoke<HostGoing>("host_going")
      .then((found) => {
        if (live) setGoing(found);
      })
      .catch(() => undefined);
    return () => {
      live = false;
    };
  }, [open]);
  const stops = signOutStopsLine(going);

  useEffect(() => {
    if (open) setRemoveData(false);
    setBrowserWebviewsSuspended(open, "sign-out-sheet");
    return () => setBrowserWebviewsSuspended(false, "sign-out-sheet");
  }, [open]);

  const close = () => useSignOutSheetStore.setState({ open: false });
  const signOut = () => {
    close();
    void logout({ removeData }).catch((error: unknown) =>
      reportSystemError({ scope: "account:sign-out", title: "Could not sign out", error }),
    );
  };

  return (
    <Dialog open={open} onOpenChange={(next) => (next ? undefined : close())}>
      <DialogContent aria-describedby="sign-out-description" className="max-w-110">
        <DialogHeader>
          <DialogTitle>Sign out of Misty?</DialogTitle>
          <DialogDescription id="sign-out-description">
            Your agents and chats stay on this computer for when you sign in again.
            {stops ? ` ${stops}` : ""}
          </DialogDescription>
        </DialogHeader>
        <div className="flex items-start gap-3">
          <Checkbox
            id={removeDataId}
            className="mt-0.5"
            aria-describedby={`${removeDataId}-detail`}
            checked={removeData}
            onCheckedChange={(checked) => setRemoveData(checked === true)}
          />
          <div className="grid min-w-0 gap-0.5">
            <Label htmlFor={removeDataId}>
              <Text as="span" size="control" tone="default" weight="regular" wrap>
                Also remove my browsing data from this computer
              </Text>
            </Label>
            <Text id={`${removeDataId}-detail`} size="meta" tone="muted" wrap>
              Erases tabs, bookmarks, passwords, history and website sign-ins here.
            </Text>
          </div>
        </div>
        <DialogFooter>
          <Button variant="quiet" size="lg" onClick={close}>
            Cancel
          </Button>
          <Button variant="primary" size="lg" onClick={signOut}>
            Sign out
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
