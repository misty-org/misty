import { useEffect, useMemo, useState } from "react";
import { Button, notify } from "@misty/ui";
import type { AgentProfileInput } from "@/shared/schemas";
import { blocksAgent, useEngineReadiness } from "@/features/agents/engines/engine_readiness";
import { mistyEngine } from "@/features/agents/engines/engines_api";
import { openAgentsHub } from "@/features/agents/hub/agents_hub_store";
import { requestOpenExplore } from "@/shared/lib/open_explore";
import {
  computerKit,
  kitItemName,
  kitOf,
  missingKitLine,
  useComputerKit,
  useMissingKit,
  type KitKind,
  type MissingKitItem,
} from "./agent_kit";
import { installKit } from "./install_kit";

type ReadyAgent = Pick<AgentProfileInput, "engine" | KitKind>;

const exploreTabs: Partial<Record<KitKind, string>> = {
  skills: "skills",
  plugins: "plugins",
  mcp_servers: "mcps",
};

function openWhatsLeft(left: MissingKitItem[]) {
  const first = left[0];
  if (!first) return;
  const tab = exploreTabs[first.kind];
  if (tab) requestOpenExplore(tab, undefined, kitItemName(first.kind, first.id, null));
  else openAgentsHub("connections");
}

export async function getReady(missing: MissingKitItem[], engine: string) {
  if (!missing.length) return;
  const outcome = await installKit(missing, engine);
  openWhatsLeft(outcome.left);
  const done = [
    outcome.installed.length ? `Installed ${outcome.installed.join(", ")}.` : "",
    outcome.signIns.length ? `Sign in to ${outcome.signIns.join(", ")} in your browser.` : "",
    outcome.left.length ? "The rest needs you, in the page that opened." : "",
  ]
    .filter(Boolean)
    .join(" ");
  if (outcome.failed.length)
    notify({ message: `Couldn't get ${outcome.failed.join("; ")}`, tone: "error" });
  else if (done) notify({ message: done });
}

export function useAgentReadiness(agent: ReadyAgent | undefined) {
  const engine = agent?.engine && agent.engine !== mistyEngine ? agent.engine : "";
  const readiness = useEngineReadiness(engine);
  const engineHeld = Boolean(engine) && blocksAgent(readiness.state);
  const key = JSON.stringify(agent ? kitOf(agent) : null);
  const kit = useMemo(() => kitOf(JSON.parse(key) ?? {}), [key]);
  const missing = useMissingKit(kit, engine);
  const here = useComputerKit();
  useEffect(() => {
    const refresh = () => void computerKit(true);
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, []);
  const gaps = missing ?? [];
  return {
    engine,
    view: readiness.view,
    state: readiness.state,
    engineHeld,
    missing: gaps,
    kitHeld: gaps.length > 0,
    held: engineHeld || gaps.length > 0,
    kitLine: missingKitLine(gaps, here),
  };
}

export function GetReadyButton({
  missing,
  engine,
  size,
}: {
  missing: MissingKitItem[];
  engine: string;
  size?: "sm" | "md";
}) {
  const [busy, setBusy] = useState(false);
  if (!missing.length) return null;
  return (
    <Button
      size={size}
      disabled={busy}
      onClick={() => {
        setBusy(true);
        void getReady(missing, engine).finally(() => setBusy(false));
      }}
    >
      Get ready
    </Button>
  );
}
