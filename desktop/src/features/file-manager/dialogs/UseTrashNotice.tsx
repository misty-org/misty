import { useCallback, useEffect, useRef, useState } from "react";
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
  Button,
} from "@misty-ui/desktop";
import { disk } from "@/features/file-access";
import { finderTrash } from "@/features/file-manager/settings/filesChoices";

/**
 * Before anything first goes to a Trash macOS keeps closed to Misty, says that it comes back only
 * in Finder. `ready` answers whether to go on; render `notice` once where it is asked.
 */
export function useTrashNotice() {
  const [open, setOpen] = useState(false);
  const answer = useRef<((goOn: boolean) => void) | null>(null);
  const settle = useCallback((goOn: boolean) => {
    answer.current?.(goOn);
    answer.current = null;
    setOpen(false);
  }, []);
  useEffect(() => () => answer.current?.(false), []);

  const ready = useCallback(async () => {
    if (finderTrash.accepted()) return true;
    const access = await disk.granted().catch(() => null);
    if (access !== "system") return true;
    answer.current?.(false);
    return new Promise<boolean>((resolve) => {
      answer.current = resolve;
      setOpen(true);
    });
  }, []);

  const notice = (
    <AlertDialog open={open} onOpenChange={(next) => !next && settle(false)}>
      <AlertDialogContent>
        <AlertDialogHeader>
          <AlertDialogTitle>Misty can't take items back out of the Trash</AlertDialogTitle>
          <AlertDialogDescription>
            macOS keeps the Trash closed to Misty, so you'll have to put items back in Finder. To
            undo it here instead, give Misty Full Disk Access first.
          </AlertDialogDescription>
        </AlertDialogHeader>
        <AlertDialogFooter>
          <AlertDialogCancel>Cancel</AlertDialogCancel>
          <Button
            onClick={() => {
              settle(false);
              void disk.openFullDiskSettings();
            }}
          >
            Open Full Disk Access
          </Button>
          <AlertDialogAction
            onClick={() => {
              finderTrash.accept();
              settle(true);
            }}
          >
            Continue
          </AlertDialogAction>
        </AlertDialogFooter>
      </AlertDialogContent>
    </AlertDialog>
  );
  return { ready, notice };
}
