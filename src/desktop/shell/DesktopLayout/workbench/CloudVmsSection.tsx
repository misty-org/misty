import { useEffect, useState } from "react";
import { Cloud, Plus, Trash2 } from "lucide-react";
import {
  Badge,
  Button,
  Field,
  IconButton,
  Input,
  OverflowFadeText,
  PaneLoading,
  Text,
  notify,
} from "@misty/ui";
import { hasTauriInternals } from "@/shared/platform/tauri";
import {
  cloudVMHostId,
  createCloudVM,
  deleteCloudVM,
  listCloudVMs,
  type CloudVM,
} from "./cloud_vms";

export function CloudVmsSection({
  open,
  selectedHostId,
  manageOnly,
  worktreeId,
  onPick,
}: {
  open: boolean;
  selectedHostId: string;
  manageOnly: boolean;
  worktreeId?: string;
  onPick(hostId: string): void;
}) {
  const [vms, setVms] = useState<CloudVM[]>([]);
  const [configured, setConfigured] = useState(true);
  const [loading, setLoading] = useState(false);
  const [creating, setCreating] = useState(false);
  const [busy, setBusy] = useState(false);
  const [label, setLabel] = useState("");
  const [region, setRegion] = useState("");
  const [error, setError] = useState("");

  useEffect(() => {
    if (!open || !hasTauriInternals()) return;
    let active = true;
    setLoading(true);
    setError("");
    void listCloudVMs()
      .then((result) => {
        if (!active) return;
        setVms(result.vms);
        setConfigured(result.configured);
      })
      .catch((cause: unknown) => {
        if (!active) return;
        setConfigured(false);
        setError(cause instanceof Error ? cause.message : "Could not check cloud VMs.");
      })
      .finally(() => {
        if (active) setLoading(false);
      });
    return () => {
      active = false;
    };
  }, [open]);

  const handleLaunch = async () => {
    setBusy(true);
    setError("");
    try {
      const created = await createCloudVM({
        worktreeId: worktreeId?.trim() || "default",
        label,
        region,
      });
      setVms((prev) => [created, ...prev]);
      setLabel("");
      setRegion("");
      setCreating(false);
      notify({ message: `Launched cloud VM ${created.label || created.id}.` });
      if (!manageOnly) {
        onPick(cloudVMHostId(created.id));
      }
    } catch (cause: unknown) {
      setError(cause instanceof Error ? cause.message : "Could not launch cloud VM.");
    } finally {
      setBusy(false);
    }
  };

  const handleDestroy = async (vm: CloudVM) => {
    setBusy(true);
    setError("");
    try {
      await deleteCloudVM(vm.id);
      setVms((prev) => prev.filter((item) => item.id !== vm.id));
      notify({ message: `Stopped cloud VM ${vm.label || vm.id}.` });
    } catch (cause: unknown) {
      setError(cause instanceof Error ? cause.message : "Could not stop cloud VM.");
    } finally {
      setBusy(false);
    }
  };

  return (
    <div className="flex flex-col gap-1.5">
      <div className="flex items-center justify-between gap-2">
        <Text size="meta" tone="muted" weight="medium">
          Cloud VMs
        </Text>
        <Button
          size="sm"
          variant="secondary"
          disabled={!configured || loading || busy}
          onClick={() => {
            setCreating((prev) => !prev);
            setError("");
          }}
        >
          <Plus aria-hidden="true" />
          New cloud VM
        </Button>
      </div>

      {loading ? (
        <PaneLoading inline label="Checking cloud VMs" />
      ) : !configured ? (
        <div className="rounded-lg border border-edge bg-surface-subtle/30 px-3 py-2">
          <Text size="meta" tone="muted" wrap>
            Cloud VMs are not configured on this server. Set MISTY_VM_DRIVER on misty-cloud to
            provision ephemeral worktree VMs.
          </Text>
        </div>
      ) : vms.length === 0 && !creating ? (
        <div className="rounded-lg border border-edge bg-surface-subtle/30 px-3 py-2">
          <Text size="meta" tone="muted" wrap>
            Launch an ephemeral cloud VM with a per-session Ed25519 SSH key for isolated worktree
            execution.
          </Text>
        </div>
      ) : (
        vms.map((vm) => {
          const hostId = cloudVMHostId(vm.id);
          return (
            <div
              key={vm.id}
              className="flex items-center justify-between gap-2 rounded-lg border border-edge px-3 py-2"
            >
              <div className="flex min-w-0 items-center gap-2">
                <Cloud aria-hidden="true" />
                <div className="min-w-0">
                  <OverflowFadeText className="text-body font-medium">
                    {vm.label || vm.id}
                  </OverflowFadeText>
                  <OverflowFadeText className="text-meta text-ink-muted">
                    {`${vm.ssh_host}:${vm.ssh_port}`}
                  </OverflowFadeText>
                </div>
              </div>
              <div className="flex items-center gap-2">
                <Badge>{vm.region || vm.driver}</Badge>
                {!manageOnly && (
                  <Button
                    size="sm"
                    variant={selectedHostId === hostId ? "primary" : "secondary"}
                    onClick={() => onPick(hostId)}
                  >
                    {selectedHostId === hostId ? "Selected" : "Use"}
                  </Button>
                )}
                <IconButton
                  label={`Stop ${vm.label || vm.id}`}
                  disabled={busy}
                  onClick={() => void handleDestroy(vm)}
                >
                  <Trash2 aria-hidden="true" />
                </IconButton>
              </div>
            </div>
          );
        })
      )}

      {creating && configured && (
        <div className="flex flex-col gap-2 rounded-lg border border-edge bg-surface-subtle/30 p-3">
          <Field label="Label (optional)">
            <Input
              value={label}
              onChange={(event) => setLabel(event.target.value)}
              placeholder="Feature sandbox"
              disabled={busy}
            />
          </Field>
          <Field label="Region (optional)">
            <Input
              value={region}
              onChange={(event) => setRegion(event.target.value)}
              placeholder="sjc"
              disabled={busy}
            />
          </Field>
          <div className="flex justify-end gap-2">
            <Button
              size="sm"
              variant="secondary"
              disabled={busy}
              onClick={() => setCreating(false)}
            >
              Cancel
            </Button>
            <Button
              size="sm"
              variant="primary"
              disabled={busy}
              onClick={() => void handleLaunch()}
            >
              Launch VM
            </Button>
          </div>
        </div>
      )}

      {error ? (
        <Text size="meta" tone="danger" role="alert" wrap>
          {error}
        </Text>
      ) : null}
    </div>
  );
}
