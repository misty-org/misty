import { describe, expect, it } from "vitest";
import { isOpen, splitLedger, type LedgerRow } from "./ledger";

const rows: LedgerRow[] = [
  {
    id: "r1",
    requirement: "Open site A",
    state: "done",
    evidence: { kind: "tab", ref: "https://a.example" },
  },
  { id: "r2", requirement: "Open site B", state: "failed", reason: "captcha", needs: "takeover" },
];

describe("ledger", () => {
  it("leaves text without a ledger alone", () => {
    expect(splitLedger("Plain answer")).toEqual({ text: "Plain answer", rows: [] });
  });

  it("counts skipped rows as closed", () => {
    expect(rows.filter(isOpen).map((row) => row.id)).toEqual(["r2"]);
    expect(isOpen({ ...rows[1]!, state: "skipped" })).toBe(false);
  });
});
