import type { UsageDashboardReport } from "@misty-ui/shared/usage";
import { expect, it } from "vitest";
import { packReport, unpackReport } from "./usageRequests";

it("sends a usage report as plain data and reads the same one back", () => {
  const report = {
    providers: ["claude"],
    periods: ["2026-01-01"],
    byPeriod: new Map([
      ["2026-01-01", { byProvider: new Map([["claude", { totalTokens: 12, costUsd: 0.5 }]]) }],
    ]),
    missing: new Set(["codex"]),
    priced: new Set(["claude"]),
    totals: {
      totalTokens: 12,
      costUsd: 0.5,
      records: 1,
      costQuality: { cacheSavingsUsd: 0.1 },
      models: [],
    },
  } as unknown as UsageDashboardReport;
  const read = unpackReport(JSON.parse(JSON.stringify(packReport(report))));
  expect(read).toEqual(report);
});
