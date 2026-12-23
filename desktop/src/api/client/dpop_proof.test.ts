import { describe, expect, it } from "vitest";
import {
  accessTokenHash,
  asksForNewNonce,
  makeProofKeyPair,
  proofKeyFrom,
  proofTarget,
  signProof,
} from "./dpop_proof";

function decode(part: string) {
  const padded = part.replace(/-/g, "+").replace(/_/g, "/");
  return JSON.parse(atob(padded + "=".repeat((4 - (padded.length % 4)) % 4))) as Record<
    string,
    unknown
  >;
}

function bytes(part: string) {
  const padded = part.replace(/-/g, "+").replace(/_/g, "/");
  const binary = atob(padded + "=".repeat((4 - (padded.length % 4)) % 4));
  return Uint8Array.from(binary, (char) => char.charCodeAt(0));
}

describe("DPoP proofs", () => {
  it("signs an ES256 proof the public key in its header verifies", async () => {
    const pair = await makeProofKeyPair();
    expect(pair.privateKey.extractable).toBe(false);
    const key = await proofKeyFrom(pair);
    const proof = await signProof(key, "post", "https://misty.example/v1/auth/refresh?x=1#y", {
      nonce: "n-1",
      accessToken: "token",
    });
    const [header, claims, signature] = proof.split(".");
    expect(decode(header)).toEqual({ typ: "dpop+jwt", alg: "ES256", jwk: key.jwk });
    const body = decode(claims);
    expect(body).toMatchObject({
      htm: "POST",
      htu: "https://misty.example/v1/auth/refresh",
      nonce: "n-1",
      ath: await accessTokenHash("token"),
    });
    expect(String(body.jti).length).toBeGreaterThanOrEqual(16);
    expect(Math.abs(Number(body.iat) - Date.now() / 1000)).toBeLessThan(5);
    const verifier = await crypto.subtle.importKey(
      "jwk",
      key.jwk,
      { name: "ECDSA", namedCurve: "P-256" },
      false,
      ["verify"],
    );
    const verified = await crypto.subtle.verify(
      { name: "ECDSA", hash: "SHA-256" },
      verifier,
      bytes(signature),
      new TextEncoder().encode(`${header}.${claims}`),
    );
    expect(verified).toBe(true);
  });

  it("names a target without its query or fragment", () => {
    expect(proofTarget("https://Misty.Example:8443/v1/me?a=b#c")).toBe(
      "https://misty.example:8443/v1/me",
    );
  });

  it("asks again only when the server hands a fresh nonce", () => {
    const challenge = (headers: Record<string, string>, status = 401) =>
      asksForNewNonce(new Response(null, { status, headers }));
    expect(
      challenge({ "WWW-Authenticate": 'DPoP error="use_dpop_nonce"', "DPoP-Nonce": "n" }),
    ).toBe(true);
    expect(challenge({ "WWW-Authenticate": 'DPoP error="use_dpop_nonce"' })).toBe(false);
    expect(
      challenge({ "WWW-Authenticate": 'DPoP error="invalid_dpop_proof"', "DPoP-Nonce": "n" }),
    ).toBe(false);
  });
});
