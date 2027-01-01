import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { previewSetupImport, type SetupItem, type SetupPreview } from "@api/native/sessionImport";
import { failureText } from "./worktrees";

/** The skills, instructions and MCP servers that can come along, and the ones picked. */
export function useSetupImport(open: boolean, accountId: string) {
  const [setup, setSetup] = useState<SetupPreview | null>(null);
  const [setupLoading, setSetupLoading] = useState(false);
  const [setupError, setSetupError] = useState<string | null>(null);
  const [setupTarget, setSetupTarget] = useState<string | undefined>(undefined);
  const [setupKeys, setSetupKeys] = useState<Set<string>>(() => new Set());
  const setupLook = useRef(0);

  const lookAtSetup = useCallback(
    async (target: string | undefined) => {
      const look = ++setupLook.current;
      setSetupLoading(true);
      setSetupError(null);
      try {
        const found = await previewSetupImport({ account: accountId || undefined, target });
        if (look !== setupLook.current) return;
        setSetup(found);
        // Another agent may already have what was picked.
        const ready = new Set(
          found.items.filter((item) => item.status === "ready").map((item) => item.id),
        );
        setSetupKeys((prev) => new Set([...prev].filter((id) => ready.has(id))));
      } catch (reason) {
        if (look === setupLook.current) setSetupError(failureText(reason));
      } finally {
        if (look === setupLook.current) setSetupLoading(false);
      }
    },
    [accountId],
  );

  useEffect(() => {
    if (!open) return;
    void lookAtSetup(setupTarget);
  }, [lookAtSetup, open, setupTarget]);

  const clearSetup = useCallback(() => {
    setSetup(null);
    setSetupTarget(undefined);
    setSetupKeys(new Set());
  }, []);

  const selectedSetup = useMemo(
    () => (setup?.items ?? []).filter((item) => setupKeys.has(item.id)),
    [setup, setupKeys],
  );
  const setupTargetName =
    setup?.targets.find((target) => target.id === setup.target)?.name ?? "the agent";

  const toggleSetup = (item: SetupItem) => {
    if (item.status !== "ready") return;
    setSetupKeys((prev) => {
      const next = new Set(prev);
      if (next.has(item.id)) next.delete(item.id);
      else next.add(item.id);
      return next;
    });
  };

  return {
    setup,
    setupLoading,
    setupError,
    setupKeys,
    selectedSetup,
    setupTargetName,
    setSetupTarget,
    toggleSetup,
    clearSetup,
    lookAgain: () => void lookAtSetup(setupTarget),
  };
}
