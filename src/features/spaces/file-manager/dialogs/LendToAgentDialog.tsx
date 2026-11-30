import { useEffect, useMemo, useState } from "react";
import {
  Button,
  ChoiceGroup,
  Dialog,
  DialogBody,
  DialogContent,
  DialogFooter,
  DialogHeader,
  DialogTitle,
  Field,
  notify,
  OptionSelect,
  SearchablePicker,
} from "@misty/ui";
import { useAgentAccountId, usePersonalAgentsStore } from "@/features/agents";
import { disk, outsideAgentsApi, type OutsideAgent } from "@/features/files";
import { messageOf } from "../format";
import { nameOf } from "../model";

const lengths = [
  { value: "60", label: "For an hour" },
  { value: "240", label: "For 4 hours" },
  { value: "720", label: "For 12 hours" },
  { value: "standing", label: "For 30 days" },
] as const;

type Access = "read" | "write";

export function LendToAgentDialog({ path, onClose }: { path: string; onClose(): void }) {
  const accountId = useAgentAccountId();
  const agents = usePersonalAgentsStore((state) => state.agents);
  useEffect(() => {
    if (accountId && !usePersonalAgentsStore.getState().agents.length)
      void usePersonalAgentsStore.getState().load(accountId);
  }, [accountId]);
  const [outside, setOutside] = useState<OutsideAgent[]>([]);
  useEffect(() => {
    void outsideAgentsApi.list().then(
      ([listed]) => setOutside(listed),
      () => setOutside([]),
    );
  }, []);
  const options = useMemo(
    () => [
      ...agents
        .filter((agent) => agent.enabled)
        .map((agent) => ({ value: agent.id, label: agent.name })),
      ...outside.map((agent) => ({ value: agent.agentId, label: agent.name })),
    ],
    [agents, outside],
  );
  const [agentId, setAgentId] = useState<string | null>(null);
  const [access, setAccess] = useState<Access>("read");
  const [length, setLength] = useState<string>("60");
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const lend = async () => {
    if (!agentId) {
      setError("Pick an agent first.");
      return;
    }
    setBusy(true);
    setError(null);
    try {
      await disk.lendFolder({
        agentId,
        path,
        writes: access === "write",
        standing: length === "standing",
        minutes: length === "standing" ? undefined : Number(length),
      });
      const name = options.find((option) => option.value === agentId)?.label ?? "The agent";
      notify({ message: `${name} can ${access === "write" ? "change" : "read"} ${nameOf(path)}.` });
      onClose();
    } catch (cause) {
      setError(messageOf(cause, "The folder couldn't be lent."));
    } finally {
      setBusy(false);
    }
  };

  return (
    <Dialog open onOpenChange={(open) => !open && onClose()}>
      <DialogContent aria-describedby={undefined}>
        <DialogHeader>
          <DialogTitle>{`Lend ${nameOf(path)} to an agent`}</DialogTitle>
        </DialogHeader>
        <DialogBody>
          <div className="grid gap-4">
            <Field label="Agent" error={error ?? undefined}>
              <SearchablePicker
                label="Agent"
                placeholder="Pick an agent"
                options={accountId ? options : undefined}
                value={agentId}
                searchLabel="Search agents"
                emptyLabel="No agents match"
                onPick={(value) => {
                  setAgentId(value);
                  setError(null);
                }}
              />
            </Field>
            <Field label="Access">
              <ChoiceGroup<Access>
                label="Access"
                value={access}
                onChange={setAccess}
                options={[
                  { value: "read", label: "Read" },
                  { value: "write", label: "Read and change" },
                ]}
              />
            </Field>
            <Field label="How long">
              <OptionSelect value={length} options={lengths} onValueChange={setLength} />
            </Field>
          </div>
        </DialogBody>
        <DialogFooter>
          <Button variant="quiet" onClick={onClose}>
            Cancel
          </Button>
          <Button variant="primary" disabled={busy} onClick={() => void lend()}>
            Lend
          </Button>
        </DialogFooter>
      </DialogContent>
    </Dialog>
  );
}
