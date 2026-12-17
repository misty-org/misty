import { describe, expect, it } from "vitest";
import {
  isScriptConfigTrusted,
  revokeScriptConfigTrust,
  trustScriptConfig,
} from "./script_trust";

const HASH_A = "a".repeat(64);
const HASH_B = "b".repeat(64);

describe("script_trust", () => {
  it("trusts a repo config by path, filename, and SHA-256 hash", () => {
    const scope = "acct:default:win:trust-1";
    expect(isScriptConfigTrusted(scope, "/work/app", "misty.json", HASH_A)).toBe(false);

    trustScriptConfig(scope, "/work/app/", "misty.json", HASH_A);
    expect(isScriptConfigTrusted(scope, "/work/app", "misty.json", HASH_A)).toBe(true);
    expect(isScriptConfigTrusted(scope, "/work/app", "orca.yaml", HASH_A)).toBe(false);
  });

  it("invalidates trust whenever the file SHA-256 changes", () => {
    const scope = "acct:default:win:trust-2";
    trustScriptConfig(scope, "/work/app", "orca.yaml", HASH_A);
    expect(isScriptConfigTrusted(scope, "/work/app", "orca.yaml", HASH_A)).toBe(true);
    expect(isScriptConfigTrusted(scope, "/work/app", "orca.yaml", HASH_B)).toBe(false);
  });

  it("revokes trust cleanly", () => {
    const scope = "acct:default:win:trust-3";
    trustScriptConfig(scope, "/work/app", "t3.json", HASH_A);
    revokeScriptConfigTrust(scope, "/work/app");
    expect(isScriptConfigTrusted(scope, "/work/app", "t3.json", HASH_A)).toBe(false);
  });
});
