import {
  Badge,
  BotIcon,
  Table,
  TableBody,
  TableCell,
  TableHead,
  TableHeader,
  TableRow,
  Text,
} from "@misty-ui/desktop";
import type { BotResultsRow } from "./botResultsRows";

export function BotResultsTable({ rows }: { rows: readonly BotResultsRow[] }) {
  return (
    <div className="flex flex-col gap-1.5">
      <Text size="meta" weight="medium">
        Results by Bot (from recorded job runs)
      </Text>
      <div className="overflow-hidden rounded-[var(--radius-md)] border border-[var(--workbench-divider)]">
        <Table>
          <TableHeader className="bg-row-hover">
            <TableRow>
              <TableHead>Bot</TableHead>
              <TableHead>Runs</TableHead>
              <TableHead>Delivered</TableHead>
              <TableHead>Revisions</TableHead>
              <TableHead>Defects</TableHead>
              <TableHead>Cost</TableHead>
            </TableRow>
          </TableHeader>
          <TableBody>
            {rows.map(({ bot, runCount, delivered, revisions, defects, costUsd }) => (
              <TableRow key={bot.botId}>
                <TableCell>
                  <div className="flex items-center gap-2">
                    <BotIcon
                      state="idle"
                      seed={bot.botId}
                      variant={bot.avatar || undefined}
                      className="size-4"
                    />
                    <span className="font-medium">{bot.name}</span>
                  </div>
                </TableCell>
                <TableCell className="tabular-nums">{runCount}</TableCell>
                <TableCell className="tabular-nums">{delivered}</TableCell>
                <TableCell className="tabular-nums">{revisions}</TableCell>
                <TableCell className="tabular-nums">
                  {defects > 0 ? <Badge tone="red">{defects}</Badge> : "0"}
                </TableCell>
                <TableCell className="tabular-nums">${costUsd.toFixed(2)}</TableCell>
              </TableRow>
            ))}
          </TableBody>
        </Table>
      </div>
    </div>
  );
}
