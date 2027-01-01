import { emptyUsage, percentage, resetLabel, rosterRows } from "@misty-ui/shared/usage";
import {
  canCheck,
  checkExplanation,
  limitProviderIds,
  limitProviderNames,
  providerUsage,
  type CheckableProvider,
  type ProviderLimits,
} from "@misty/agent-kit/usage/providerUsage";
import { AgentLogo, Button, ConfirmSheet, Meter, Text } from "@misty-ui/mobile";
import { useEffect, useState } from "react";
import { View } from "react-native";

/** Each agent's plan and how much of it is used, the fullest first. */
export function Limits({
  providers,
  computer,
  doing,
  onCheck,
}: {
  providers: readonly ProviderLimits[];
  computer: string;
  doing?: string;
  onCheck: (id: CheckableProvider) => Promise<unknown>;
}) {
  const [now, setNow] = useState(() => Date.now());
  const [asking, setAsking] = useState<CheckableProvider>();
  const [open, setOpen] = useState(false);
  useEffect(() => {
    const timer = setInterval(() => setNow(Date.now()), 60_000);
    return () => clearInterval(timer);
  }, []);
  const rows = rosterRows(
    limitProviderIds.map((id) =>
      providerUsage(
        id,
        providers.find((item) => item.id === id),
      ),
    ),
    now,
  );
  return (
    <>
      {rows.map((row) => (
        <View key={row.id} className="mx-3 gap-3 rounded-xl bg-row-hover px-3.5 py-3">
          <View className="flex-row items-center gap-2.5">
            <AgentLogo agent={row.id} />
            <Text weight="medium" className="min-w-0 flex-1">
              {row.label}
            </Text>
            {row.plan ? (
              <Text size="meta" tone="muted">
                {row.plan}
              </Text>
            ) : null}
          </View>
          {row.windows.map((window) => (
            <Meter
              key={window.id}
              label={window.label}
              value={[
                window.blocked
                  ? "Limit reached"
                  : `${percentage(window.usedPercent, "used")}% used`,
                window.resetsAt ? resetLabel(window.resetsAt, now) : undefined,
              ]
                .filter(Boolean)
                .join(", ")}
              share={window.usedPercent / 100}
            />
          ))}
          {row.error ? (
            <Text size="meta" tone="danger">
              {row.error}
            </Text>
          ) : row.windows.length ? (
            row.note ? (
              <Text size="meta" tone="muted">
                {row.note}
              </Text>
            ) : null
          ) : (
            <Text size="meta" tone="muted">
              {emptyUsage(row)}
            </Text>
          )}
          {canCheck(row.id) && providers.some((item) => item.id === row.id) ? (
            <Button
              label="Check usage"
              busy={doing === row.id}
              disabled={Boolean(doing)}
              className="self-start"
              onPress={() => {
                if (!canCheck(row.id)) return;
                setAsking(row.id);
                setOpen(true);
              }}
            />
          ) : null}
        </View>
      ))}
      <ConfirmSheet
        open={open}
        onClose={() => setOpen(false)}
        title={`Check ${asking ? limitProviderNames[asking] : ""} usage?`}
        body={asking && checkExplanation(asking, computer)}
        confirm="Check usage"
        onConfirm={() => {
          if (asking) void onCheck(asking);
        }}
      />
    </>
  );
}
