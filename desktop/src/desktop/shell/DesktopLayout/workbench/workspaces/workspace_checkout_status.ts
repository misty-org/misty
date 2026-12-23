import { useLayoutEffect } from "react";
import { create } from "zustand";
import type { WorkspaceFolder } from "./workspace_folder";

interface CheckoutReport {
  scope: string;
  workspaceId: string;
  path: string;
  branch?: string;
}

// A verified Workbench checkout may not belong to a Space project. Its branch
// can be shared with this window's cards while the reporting view is mounted.
// No additional directory probes, persistence or cross-Space publication.
export const useCheckoutReports = create<{ reports: ReadonlyMap<symbol, CheckoutReport> }>(() => ({
  reports: new Map(),
}));

export function useWorkspaceCheckoutStatus(
  scope: string,
  workspaceId: string,
  path: string | undefined,
  folder: WorkspaceFolder | undefined,
  unavailable: boolean,
) {
  const verified = !!path && folder?.path === path;
  const branch =
    verified && folder?.git
      ? folder.git.branch?.replace(/^refs\/heads\//, "") || "Detached HEAD"
      : undefined;
  useLayoutEffect(() => {
    if (!scope || !path || (!verified && !unavailable)) return;
    const token = Symbol();
    useCheckoutReports.setState((state) => ({
      reports: new Map(state.reports).set(token, { scope, workspaceId, path, branch }),
    }));
    return () => {
      useCheckoutReports.setState((state) => {
        const reports = new Map(state.reports);
        reports.delete(token);
        return { reports };
      });
    };
  }, [scope, workspaceId, path, verified, unavailable, branch]);
}
