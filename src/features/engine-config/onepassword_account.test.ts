import { describe, expect, it } from "vitest";
import {
  getOnePasswordAccount,
  maskSecretValue,
  setOnePasswordAccount,
} from "./onepassword_account";

describe("onepassword_account", () => {
  it("persists validated 1Password account selections and rejects invalid values", () => {
    const scope = "acct:default:win:1p-1";
    expect(getOnePasswordAccount(scope)).toBeNull();
    expect(setOnePasswordAccount(scope, "bad account; rm -rf")).toBe(false);
    expect(getOnePasswordAccount(scope)).toBeNull();

    expect(setOnePasswordAccount(scope, "team.1password.com")).toBe(true);
    expect(getOnePasswordAccount(scope)).toBe("team.1password.com");

    expect(setOnePasswordAccount(scope, null)).toBe(true);
    expect(getOnePasswordAccount(scope)).toBeNull();
  });

  it("masks secret values without leaking short secrets", () => {
    expect(maskSecretValue("short")).toBe("••••••••");
    expect(maskSecretValue("secret-token-9876")).toBe("••••••••9876");
  });
});
