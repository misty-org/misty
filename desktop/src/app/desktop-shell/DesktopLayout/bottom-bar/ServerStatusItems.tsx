import { currentAPIBase, isMistyCloud, useServerChoice } from "@api/deployment/serverChoice";
import { useProxyStatus } from "@features/agents/engine-config/network";
import { useSpacesConnection } from "@features/spaces";
import { openSettings } from "@features/settings";
import { openServerDialog } from "@shared/lib/serverDialog";
import { Button, OverflowFadeText, StateMark } from "@misty-ui/desktop";

function useServerName(): string {
  const choice = useServerChoice((state) => state.choice);
  const base = choice ? (choice.mode === "server" ? choice.url : "") : currentAPIBase();
  if (!base) return "";
  if (isMistyCloud(choice)) return "Misty Cloud";
  try {
    return new URL(base).host;
  } catch {
    return base;
  }
}

export function ConnectionProblem() {
  const name = useServerName();
  const connection = useSpacesConnection((state) => state.state);
  if (!name || connection !== "reconnecting") return null;
  return (
    <Button
      variant="quiet"
      icon={<StateMark kind="waiting" label="Reconnecting" />}
      onClick={() => openServerDialog()}
    >
      {`Can't reach ${name}`}
    </Button>
  );
}

function proxyHostLabel(url: string | null): string {
  if (!url) return "proxy";
  try {
    return new URL(url).host || url;
  } catch {
    return url;
  }
}

export function ProxyStatus() {
  const status = useProxyStatus();
  if (!status?.enabled) return null;
  const host = proxyHostLabel(status.url);
  const label = status.reachable
    ? `Proxy active (${host})`
    : (status.error ?? `Can't reach proxy (${host})`);
  return (
    <Button
      variant="quiet"
      shrink
      className="max-w-60"
      icon={<StateMark kind={status.reachable ? "online" : "failed"} label={label} />}
      onClick={() => openSettings("network")}
    >
      <OverflowFadeText>
        {status.reachable ? `Proxy (${host})` : `Proxy unreachable (${host})`}
      </OverflowFadeText>
    </Button>
  );
}
