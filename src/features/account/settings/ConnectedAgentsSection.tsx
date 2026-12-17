// Consent states adapted from T3 Code ConnectAgentSurface at 3230a8a3.
// MIT © 2026 T3 Tools Inc. See NOTICE.
import { useCallback, useEffect, useRef, useState } from "react";
import { Button, ConnectAgentDialog, notify, type ConnectAgentDialogProps } from "@misty/ui";
import { apiRequest } from "@/api/client/request";
import { readAPISessionGeneration } from "@/api/client/session";
import { currentAPIBase, useServerChoice } from "@/api/deployment/server_choice";
import { DesktopSettingsRow as Row } from "@/features/settings";
import { onWindowFocus } from "@/shared/platform/window_focus";
import { useUserStore } from "@/features/account/sessions/use_user_store";

const readWrite = "mcp:read mcp:write";
type Connection = {
  id: string;
  client_name: string;
  origin: string;
  scope: "mcp:read" | typeof readWrite;
  space_id: string;
  expires_at: string;
};
type Spaces = ConnectAgentDialogProps["spaces"];
type Owner = {
  account: string;
  server: string;
  spaces: Spaces;
  generation: number;
};
type Review = { code: string; item: Connection };

function ConnectAgent({
  owner,
  onComplete,
  onClose,
}: {
  owner: Owner;
  onComplete: (approved: boolean) => void;
  onClose: () => void;
}) {
  const [review, setReview] = useState<Review>();
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const lock = useRef(false);
  const request = useRef<AbortController | null>(null);
  useEffect(
    () => () => {
      request.current?.abort();
    },
    [],
  );
  async function submit(
    code: string,
    decision?: Parameters<ConnectAgentDialogProps["onDecision"]>[0],
  ) {
    if (
      lock.current ||
      owner.generation !== readAPISessionGeneration() ||
      owner.server !== currentAPIBase()
    )
      return;
    const controller = new AbortController();
    request.current = controller;
    lock.current = true;
    setBusy(true);
    setError("");
    try {
      const item = await apiRequest<Connection>("/me/mcp/review", {
        method: "POST",
        signal: controller.signal,
        body: JSON.stringify({
          decision: decision?.action ?? "lookup",
          code,
          id: review?.item.id,
          ...(decision?.action === "approve"
            ? {
                space_id: decision.spaceId,
                scope: decision.access === "read-write" ? readWrite : "mcp:read",
              }
            : {}),
        }),
      });
      if (controller.signal.aborted || owner.generation !== readAPISessionGeneration()) return;
      if (decision) onComplete(decision.action === "approve");
      else if (item.id && item.origin && Number.isFinite(Date.parse(item.expires_at)))
        setReview({ code, item });
      else setError("The server returned an incomplete request.");
    } catch {
      if (!controller.signal.aborted)
        setError(
          decision
            ? "Could not confirm the decision. Check your connections before trying again."
            : "Could not find this request. Check the code and your Misty server.",
        );
    } finally {
      lock.current = false;
      if (!controller.signal.aborted) setBusy(false);
    }
  }
  return (
    <ConnectAgentDialog
      account={owner.account}
      server={owner.server}
      spaces={owner.spaces}
      busy={busy}
      error={error}
      review={
        review
          ? {
              name: review.item.client_name,
              origin: review.item.origin,
              spaceId: review.item.space_id,
              expiresAt: Date.parse(review.item.expires_at),
              ceiling: review.item.scope === readWrite ? "read-write" : "read-only",
            }
          : undefined
      }
      onLookup={(code) => void submit(code)}
      onDecision={(decision) => {
        if (review) void submit(review.code, decision);
      }}
      onClose={onClose}
    />
  );
}

function AgentAccessRows(owner: Owner) {
  const [open, setOpen] = useState(false);
  const [connections, setConnections] = useState<Connection[]>([]);
  const [failed, setFailed] = useState(false);
  const [removing, setRemoving] = useState("");
  const pending = useRef<AbortController | null>(null);
  const load = useCallback(() => {
    pending.current?.abort();
    const request = new AbortController();
    pending.current = request;
    void apiRequest<Connection[]>("/me/mcp/connections", { signal: request.signal })
      .then((items) => {
        if (request.signal.aborted) return;
        setConnections(items);
        setFailed(false);
      })
      .catch(() => {
        if (!request.signal.aborted) setFailed(true);
      });
  }, []);
  useEffect(() => {
    load();
    const dispose = onWindowFocus(load);
    return () => {
      dispose();
      pending.current?.abort();
    };
  }, [load]);
  async function revoke(id: string) {
    if (
      removing ||
      owner.generation !== readAPISessionGeneration() ||
      owner.server !== currentAPIBase()
    )
      return;
    setRemoving(id);
    try {
      await apiRequest("/me/mcp/revoke", { method: "POST", body: JSON.stringify({ id }) });
      if (owner.generation !== readAPISessionGeneration()) return;
      setConnections((current) => current.filter((item) => item.id !== id));
      load();
    } catch {
      if (owner.generation === readAPISessionGeneration())
        notify({ message: "Could not disconnect the agent. Try again.", tone: "error" });
    } finally {
      setRemoving("");
    }
  }
  return (
    <>
      <Row
        label="Connected agents"
        description="Review an MCP request from a local agent and choose one Space."
      >
        <Button variant="secondary" onClick={() => setOpen(true)}>
          Connect agent
        </Button>
      </Row>
      {failed ? (
        <Row label="Could not load connected agents">
          <Button variant="quiet" onClick={load}>
            Retry
          </Button>
        </Row>
      ) : null}
      {connections.map((item) => (
        <Row
          key={item.id}
          label={item.client_name}
          description={
            <>
              <bdi dir="ltr">{item.origin}</bdi>
              {" / "}
              {owner.spaces.find((space) => space.id === item.space_id)?.name ??
                "Unavailable Space"}
              {" / "}
              {item.scope === readWrite ? "Read and write" : "Read only"}
            </>
          }
        >
          <Button variant="secondary" disabled={!!removing} onClick={() => void revoke(item.id)}>
            Disconnect
          </Button>
        </Row>
      ))}
      {open ? (
        <ConnectAgent
          owner={owner}
          onClose={() => setOpen(false)}
          onComplete={(approved) => {
            setOpen(false);
            load();
            notify({
              message: approved
                ? "Approved. Return to your browser to finish connecting."
                : "Request denied. Return to your browser to finish.",
            });
          }}
        />
      ) : null}
    </>
  );
}

export function ConnectedAgentsSection({ spaces }: { spaces: Spaces }) {
  const user = useUserStore((state) => state.me);
  const accountId = useUserStore((state) => state.accountId);
  const choice = useServerChoice((state) => state.choice);
  if (!user || choice?.mode !== "server") return null;
  const generation = readAPISessionGeneration();
  return (
    <AgentAccessRows
      key={JSON.stringify([accountId, user.id, choice.url, generation])}
      account={user.email}
      server={choice.url}
      spaces={spaces}
      generation={generation}
    />
  );
}
