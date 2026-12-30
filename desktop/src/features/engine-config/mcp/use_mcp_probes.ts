import { useCallback, useEffect, useState } from "react";
import { listenDirectApps } from "@/api/direct_apps";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { errorMessageOf } from "./error_message";
import type { McpToolsListResult } from "./types";

type ProbeTools = (entryId: string, planFingerprint?: string) => Promise<McpToolsListResult>;

export type McpProbes = ReturnType<typeof useMcpProbes>;

/** What each server answered when it was last checked, and which ones show their tools. */
export function useMcpProbes(probeTools: ProbeTools) {
  const [expandedKeys, setExpandedKeys] = useState<Record<string, boolean>>({});
  const [probeResults, setProbeResults] = useState<Record<string, McpToolsListResult>>({});
  const [probingKeys, setProbingKeys] = useState<Record<string, boolean>>({});
  const native = hasTauriInternals();

  const runProbe = useCallback(
    async (entryId: string, planFingerprint?: string) => {
      setProbingKeys((prev) => ({ ...prev, [entryId]: true }));
      try {
        const result = await probeTools(entryId, planFingerprint);
        setProbeResults((prev) => ({ ...prev, [entryId]: result }));
      } catch (cause) {
        const message = errorMessageOf(cause, "Couldn't probe this MCP server.");
        setProbeResults((prev) => ({
          ...prev,
          [entryId]: {
            status: "failed",
            message,
            serverName: null,
            protocolVersion: null,
            instructions: null,
            tools: [],
            toolCount: 0,
            elapsedMs: 0,
            supportsOauth: false,
          },
        }));
      } finally {
        setProbingKeys((prev) => ({ ...prev, [entryId]: false }));
      }
    },
    [probeTools],
  );

  // Re-probe any server waiting on OAuth sign-in once the browser flow finishes.
  useEffect(() => {
    if (!native) return;
    const stop = listenDirectApps((outcome) => {
      if (!outcome.ok) return;
      const needsAuthIds = Object.entries(probeResults)
        .filter(([, result]) => result.status === "needs_auth")
        .map(([id]) => id);
      for (const id of needsAuthIds) {
        void runProbe(id);
      }
    });
    return () => {
      void stop.then((unlisten) => unlisten());
    };
  }, [native, probeResults, runProbe]);

  const toggleExpanded = (key: string, autoProbe?: () => void) => {
    setExpandedKeys((prev) => {
      const next = !prev[key];
      if (next && !probeResults[key] && !probingKeys[key] && autoProbe) {
        autoProbe();
      }
      return { ...prev, [key]: next };
    });
  };

  const expand = (key: string) => setExpandedKeys((prev) => ({ ...prev, [key]: true }));

  const forget = (key: string) =>
    setProbeResults((prev) => {
      const next = { ...prev };
      delete next[key];
      return next;
    });

  return {
    stateOf: (key: string) => ({
      result: probeResults[key],
      probing: Boolean(probingKeys[key]),
      expanded: Boolean(expandedKeys[key]),
    }),
    runProbe,
    toggleExpanded,
    expand,
    forget,
  };
}
