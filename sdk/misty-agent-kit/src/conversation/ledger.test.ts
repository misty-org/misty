import { describe, expect, it } from "vitest";
import { splitLedger } from "./ledger";

describe("ledger", () => {
  it("leaves text without a ledger alone", () => {
    expect(splitLedger("Plain answer")).toEqual({ text: "Plain answer", rows: [] });
  });
});
