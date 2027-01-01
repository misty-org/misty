import { useId, useState, type ReactNode } from "react";
import { Button, Text, ToolBody, ToolList, TurnStatus, type StepKind } from "@misty-ui/desktop";
import { useProxyStatus } from "@features/agents/engine-config/network";
import { openSettings } from "@features/settings";
import { useNow } from "@shared/hooks/useNow";
import { Fold } from "@features/agents/progress/WorkGroup";
import { tookText } from "@misty/agent-kit/progress/stepView";
import { RollingStat } from "./RollingStat";

export function LiveStatus({
  phrase,
  kind,
  since,
  tokens = 0,
  waiting = false,
  retrying = false,
  output,
}: {
  phrase: string;
  kind?: StepKind;
  since?: number;
  tokens?: number;
  waiting?: boolean;
  retrying?: boolean;
  output?: ReactNode;
}) {
  const now = useNow("second");
  const [open, setOpen] = useState(false);
  const outputId = useId();
  const proxy = useProxyStatus(retrying, { refresh: true });
  const elapsed = since === undefined ? 0 : Math.max(0, now - since);
  return (
    <>
      <TurnStatus
        phrase={phrase}
        kind={kind}
        waiting={waiting}
        elapsed={elapsed >= 1000 ? tookText(elapsed) : undefined}
        extra={
          tokens > 0 ? (
            <span className="inline-flex items-center gap-1">
              <RollingStat value={tokens} />
              {tokens === 1 ? "token" : "tokens"}
            </span>
          ) : undefined
        }
        open={output ? open : undefined}
        onToggle={output ? () => setOpen(!open) : undefined}
        controls={output ? outputId : undefined}
      />
      {retrying && proxy?.enabled ? (
        <div className="mt-1 flex items-center gap-1.5">
          <Text as="span" size="meta" tone={proxy.reachable ? "muted" : "danger"} wrap>
            {proxy.reachable
              ? `Using proxy ${proxy.url ?? ""}.`
              : (proxy.error ?? `Proxy ${proxy.url ?? ""} is unreachable.`)}
          </Text>
          <Button variant="quiet" size="sm" onClick={() => openSettings("network")}>
            Network settings
          </Button>
        </div>
      ) : null}
      {output ? (
        <Fold id={outputId} open={open} onReveal={() => setOpen(true)}>
          <ToolList label={phrase} plain>
            <li>
              <ToolBody>{output}</ToolBody>
            </li>
          </ToolList>
        </Fold>
      ) : null}
    </>
  );
}
