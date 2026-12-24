import { Text, useDiffColors, useDiffRows } from "@misty/ui-native";
import { View } from "react-native";

const signs = { added: "+", removed: "−", context: " " } as const;

/** A script, or what changed in it since the one that was approved. It is shown whole, because approving means having read it. */
export function ScriptChange({ before, after }: { before: string; after: string }) {
  const colors = useDiffColors();
  const rows = useDiffRows(before ? { path: "automation_script.sh", before, after } : undefined);
  return (
    <View className="mx-3 rounded-xl bg-row-hover px-3 py-2.5">
      {rows.length ? (
        rows.map((row, index) =>
          row.kind === "gap" ? (
            <Text key={index} size="caption" tone="muted" className="py-1">{row.lines === 1 ? "1 unchanged line" : `${row.lines} unchanged lines`}</Text>
          ) : (
            <Text key={index} mono size="caption" tone={null} className={row.kind === "context" ? "text-cream-muted" : colors[row.kind].text}>{`${signs[row.kind]} ${row.text}`}</Text>
          ),
        )
      ) : (
        <Text mono selectable size="caption">{after}</Text>
      )}
    </View>
  );
}
