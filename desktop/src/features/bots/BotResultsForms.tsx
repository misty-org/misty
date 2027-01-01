import { useState } from "react";
import { Plus } from "lucide-react";
import {
  Button,
  ChoiceGroup,
  Field,
  Input,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Text,
  TogglePills,
  notify,
} from "@misty-ui/desktop";
import type { BotDashboardTab, BotOutcomeEntry } from "@features/agents/botResults";
import type { StoredBotRecord } from "@features/agents/sessions";

/** Records what a review found, on top of what the Bot's own jobs say. */
export function BotReviewAdjustmentForm({
  bots,
  onAdd,
}: {
  bots: readonly StoredBotRecord[];
  onAdd(entry: BotOutcomeEntry): void;
}) {
  const [logBotId, setLogBotId] = useState<string>(() => bots[0]?.botId ?? "");
  const [logDelivered, setLogDelivered] = useState("1");
  const [logRevisions, setLogRevisions] = useState("0");
  const [logDefects, setLogDefects] = useState("0");
  const [logCost, setLogCost] = useState("0.00");
  const [logNote, setLogNote] = useState("");

  const addOutcome = () => {
    const targetBot = logBotId || bots[0]?.botId;
    if (!targetBot) return;
    const entry: BotOutcomeEntry = {
      id: `out_${Date.now().toString(36)}`,
      botId: targetBot,
      delivered: Math.max(0, Number.parseInt(logDelivered, 10) || 0),
      revisions: Math.max(0, Number.parseInt(logRevisions, 10) || 0),
      defects: Math.max(0, Number.parseInt(logDefects, 10) || 0),
      costUsd: Math.max(0, Number.parseFloat(logCost) || 0),
      note: logNote.trim(),
      recordedAt: Date.now(),
    };
    onAdd(entry);
    setLogNote("");
    notify({ message: "Recorded manual Bot review adjustment." });
  };

  return (
    <div className="flex flex-col gap-2">
      <Text size="caption" weight="medium">
        Log review / defect adjustment
      </Text>
      <div className="grid grid-cols-2 gap-2">
        <Field label="Bot">
          <Select value={logBotId || bots[0]?.botId} onValueChange={setLogBotId}>
            <SelectTrigger>
              <SelectValue />
            </SelectTrigger>
            <SelectContent>
              {bots.map((b) => (
                <SelectItem key={b.botId} value={b.botId} label={b.name} />
              ))}
            </SelectContent>
          </Select>
        </Field>
        <Field label="Cost (USD)">
          <Input value={logCost} onChange={(e) => setLogCost(e.target.value)} />
        </Field>
        <Field label="Delivered">
          <Input value={logDelivered} onChange={(e) => setLogDelivered(e.target.value)} />
        </Field>
        <Field label="Revisions / Defects">
          <div className="flex gap-1.5">
            <Input
              aria-label="Revisions"
              value={logRevisions}
              onChange={(e) => setLogRevisions(e.target.value)}
            />
            <Input
              aria-label="Defects"
              value={logDefects}
              onChange={(e) => setLogDefects(e.target.value)}
            />
          </div>
        </Field>
      </div>
      <div className="flex items-center gap-2">
        <Input
          placeholder="Optional note (e.g. PR #412)"
          value={logNote}
          onChange={(e) => setLogNote(e.target.value)}
        />
        <Button size="sm" variant="primary" onClick={addOutcome}>
          Log
        </Button>
      </div>
    </div>
  );
}

/** Makes a dashboard tab for all Bots or for chosen ones. */
export function BotDashboardTabForm({
  bots,
  onAdd,
}: {
  bots: readonly StoredBotRecord[];
  onAdd(tab: BotDashboardTab): void;
}) {
  const [newTabName, setNewTabName] = useState("");
  const [newTabScope, setNewTabScope] = useState<"all" | "selected">("all");
  const [newTabBotIds, setNewTabBotIds] = useState<string[]>([]);

  const toggleNewTabBot = (botId: string, chosen: boolean) => {
    setNewTabBotIds((prev) => (chosen ? [...prev, botId] : prev.filter((id) => id !== botId)));
  };

  const addTab = () => {
    const name = newTabName.trim();
    if (!name) return;
    const validIds = newTabBotIds.filter((id) => bots.some((b) => b.botId === id));
    onAdd({
      id: `tab_${Date.now().toString(36)}`,
      name,
      botIds: newTabScope === "selected" ? validIds : [],
    });
    setNewTabName("");
    setNewTabScope("all");
    setNewTabBotIds([]);
    notify({ message: `Created dashboard tab "${name}".` });
  };

  return (
    <div className="flex flex-col gap-2">
      <Text size="caption" weight="medium">
        Create custom tab
      </Text>
      <Text size="caption" tone="muted" wrap>
        Save a filtered view tab scoped to all Bots or any combination of Bots you choose.
      </Text>
      <ChoiceGroup<"all" | "selected">
        label="Bots included in custom tab"
        size="sm"
        value={newTabScope}
        onChange={setNewTabScope}
        options={[
          { value: "all", label: "All Bots" },
          { value: "selected", label: "Selected Bots" },
        ]}
      />
      {newTabScope === "selected" ? (
        <div className="max-h-28 overflow-y-auto">
          <TogglePills
            label="Bots in this tab"
            options={bots.map((b) => ({ value: b.botId, label: b.name }))}
            selected={newTabBotIds}
            onToggle={toggleNewTabBot}
          />
        </div>
      ) : null}
      <div className="flex items-center gap-2">
        <Input
          placeholder="Tab name (e.g. Release bots)"
          value={newTabName}
          onChange={(e) => setNewTabName(e.target.value)}
        />
        <Button
          size="sm"
          variant="secondary"
          icon={Plus}
          disabled={!newTabName.trim() || (newTabScope === "selected" && newTabBotIds.length === 0)}
          onClick={addTab}
        >
          Add tab
        </Button>
      </div>
    </div>
  );
}
