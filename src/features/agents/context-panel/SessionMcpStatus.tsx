// Orca NativeChatMcpTray and use-agent-session-mcp-panel, status only.
// MIT © 2026 Lovecast Inc. See NOTICE.
import { useCallback, useEffect, useRef, useState } from "react";
import * as z from "zod/mini";
import { Server } from "lucide-react";
import { ConfigurationLink, SessionMcpDialog, type SessionMcpReport } from "@misty/ui";
import { isAPISessionTransitioning, readAPISessionGeneration } from "@/api/client/session";
import { invoke } from "@/native/invoke";
import { useAgentAccountId } from "@/features/agents/personal/agent_account";
import { useProfileWindowStore, useSpaceWindowStore } from "@/features/app-windows";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { isMobileApp } from "@/shared/platform/mobile";

const identifier = z.string().check(
  z.maxLength(80),
  z.regex(/^[a-zA-Z][a-zA-Z0-9_-]*$/),
  z.refine(
    (value) =>
      !/^(?:sk-|gh[pousr]_|github_pat_|glpat-|xox[baprs]-|AKIA|ASIA)/i.test(value) &&
      value.split(/[-_]/).every((word) => word.length > 0 && word.length <= 24),
  ),
);
const statusReport = z.object({
  active: z.boolean(),
  filtered: z.boolean(),
  collectedAt: z.nullable(z.int()),
  servers: z
    .array(
      z.object({
        name: identifier,
        builtin: z.boolean(),
        status: z.enum([
          "connected",
          "pending",
          "needs-auth",
          "disabled",
          "failed",
          "not-started",
          "unreported",
        ]),
        tools: z.array(identifier).check(z.maxLength(1024)),
      }),
    )
    .check(z.maxLength(128)),
});

interface Owner {
  account: string;
  profile: string;
  windowId: string;
  spaceId: string | null;
  conversationId: string;
}
function SessionReader({ request, onClose }: { request: Owner; onClose: () => void }) {
  const [report, setReport] = useState<SessionMcpReport>();
  const [error, setError] = useState(false);
  const [busy, setBusy] = useState(true);
  const reload = useRef<() => void>(() => {});
  useEffect(() => {
    const session = readAPISessionGeneration();
    let active = true;
    let current = 0;
    let pending = false;
    const load = async () => {
      if (!active || pending || document.visibilityState === "hidden") return;
      if (session !== readAPISessionGeneration() || isAPISessionTransitioning()) {
        onClose();
        return;
      }
      pending = true;
      const id = ++current;
      setBusy(true);
      setError(false);
      try {
        const data = await invoke<unknown>("agent_session_mcp_status", { request });
        if (!active || id !== current) return;
        if (session !== readAPISessionGeneration() || isAPISessionTransitioning()) {
          onClose();
          return;
        }
        setReport(statusReport.parse(data));
      } catch {
        if (active && id === current) {
          setReport(undefined);
          setError(true);
        }
      } finally {
        if (active && id === current) {
          pending = false;
          setBusy(false);
        }
      }
    };
    const refresh = () => void load();
    reload.current = refresh;
    const visibility = () => {
      if (document.visibilityState === "hidden") {
        current++;
        pending = false;
        setReport(undefined);
      } else refresh();
    };
    refresh();
    const timer = window.setInterval(refresh, 15000);
    document.addEventListener("visibilitychange", visibility);
    window.addEventListener("focus", refresh);
    return () => {
      active = false;
      window.clearInterval(timer);
      document.removeEventListener("visibilitychange", visibility);
      window.removeEventListener("focus", refresh);
    };
  }, [request, onClose]);
  return (
    <SessionMcpDialog
      report={report}
      busy={busy}
      error={error}
      onClose={onClose}
      onReload={() => reload.current()}
    />
  );
}

export function SessionMcpStatus({ conversationId }: { conversationId: string }) {
  const account = useAgentAccountId();
  const profile = useProfileWindowStore((s) => s.profile.id);
  const windowId = useProfileWindowStore((s) => s.windowId);
  const spaceId = useSpaceWindowStore((s) => s.identity.spaceId);
  if (!hasTauriInternals() || isMobileApp() || !account || !conversationId || !windowId || !profile)
    return null;
  const owner = { account, profile, windowId, spaceId, conversationId };
  return (
    <SessionLauncher key={JSON.stringify([owner, readAPISessionGeneration()])} owner={owner} />
  );
}

function SessionLauncher({ owner }: { owner: Owner }) {
  const [request, setRequest] = useState<Owner>();
  const close = useCallback(() => setRequest(undefined), []);
  return (
    <>
      <ConfigurationLink
        icon={Server}
        label="Session MCP servers"
        onOpen={() => setRequest(owner)}
      />
      {request && <SessionReader request={request} onClose={close} />}
    </>
  );
}
