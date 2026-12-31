import { useState } from "react";
import { Plus, Trash2 } from "lucide-react";
import {
  Button,
  IconButton,
  Input,
  Select,
  SelectContent,
  SelectItem,
  SelectTrigger,
  SelectValue,
  Surface,
  Text,
  notify,
} from "@misty-ui/desktop";
import {
  addBotCustomMetric,
  readBotCustomMetrics,
  saveBotCustomMetrics,
  type BotCustomMetric,
  type BotMetricFormula,
} from "@/features/agents/botResults";
import { computeCustomMetric, type BotResultsTotals } from "./botResultsRows";

/** The person's own metrics, worked out from the totals, and the row that adds one. */
export function BotResultsMetrics({
  metrics,
  totals,
  onChange,
}: {
  metrics: readonly BotCustomMetric[];
  totals: BotResultsTotals;
  onChange(next: BotCustomMetric[]): void;
}) {
  const [newMetricName, setNewMetricName] = useState("");
  const [newMetricFormula, setNewMetricFormula] =
    useState<BotMetricFormula>("defects_per_delivery");

  const addMetric = () => {
    const name = newMetricName.trim();
    if (!name) return;
    addBotCustomMetric(name, newMetricFormula, "Custom");
    onChange(readBotCustomMetrics());
    setNewMetricName("");
    notify({ message: `Added metric "${name}".` });
  };

  const removeMetric = (id: string) => {
    const next = metrics.filter((m) => m.id !== id);
    onChange(next);
    saveBotCustomMetrics(next);
  };

  return (
    <div className="flex flex-col gap-2">
      <Text size="meta" weight="medium">
        Custom metrics
      </Text>
      <div className="grid grid-cols-2 gap-2.5 sm:grid-cols-3">
        {metrics.map((metric) => (
          <Surface
            key={metric.id}
            tone="faint"
            radius="md"
            className="flex items-center justify-between gap-2 p-3"
          >
            <div>
              <Text size="caption" tone="muted">
                {metric.name}
              </Text>
              <Text size="title" className="tabular-nums">
                {computeCustomMetric(metric.formula, totals)}
              </Text>
            </div>
            <IconButton
              size="sm"
              label={`Remove ${metric.name}`}
              onClick={() => removeMetric(metric.id)}
            >
              <Trash2 />
            </IconButton>
          </Surface>
        ))}
      </div>
      <div className="flex flex-wrap items-end gap-2">
        <Input
          className="w-44"
          placeholder="Metric name…"
          value={newMetricName}
          onChange={(e) => setNewMetricName(e.target.value)}
        />
        <Select
          value={newMetricFormula}
          onValueChange={(v) => setNewMetricFormula(v as BotMetricFormula)}
        >
          <SelectTrigger className="w-48">
            <SelectValue />
          </SelectTrigger>
          <SelectContent>
            <SelectItem value="clean_rate" label="First-pass clean rate" />
            <SelectItem value="defects_per_delivery" label="Defects per delivery" />
            <SelectItem value="revisions_per_delivery" label="Revisions per delivery" />
            <SelectItem value="cost_per_delivery" label="Cost per delivery" />
          </SelectContent>
        </Select>
        <Button
          size="sm"
          variant="secondary"
          icon={Plus}
          disabled={!newMetricName.trim()}
          onClick={addMetric}
        >
          Add metric
        </Button>
      </div>
    </div>
  );
}
