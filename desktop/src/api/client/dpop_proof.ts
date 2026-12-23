export interface ProofKey {
  privateKey: CryptoKey;
  jwk: { kty: "EC"; crv: "P-256"; x: string; y: string };
}

export interface ProofOptions {
  nonce?: string;
  accessToken?: string;
}

const encoder = new TextEncoder();

function base64url(bytes: Uint8Array): string {
  let binary = "";
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");
}

function encodePart(value: unknown): string {
  return base64url(encoder.encode(JSON.stringify(value)));
}

export function makeProofKeyPair(): Promise<CryptoKeyPair> {
  return crypto.subtle.generateKey({ name: "ECDSA", namedCurve: "P-256" }, false, [
    "sign",
  ]) as Promise<CryptoKeyPair>;
}

export async function proofKeyFrom(pair: CryptoKeyPair): Promise<ProofKey> {
  const { x, y } = await crypto.subtle.exportKey("jwk", pair.publicKey);
  if (!x || !y) throw new Error("The proof key has no public point.");
  return { privateKey: pair.privateKey, jwk: { kty: "EC", crv: "P-256", x, y } };
}

export function proofTarget(url: string): string {
  const parsed = new URL(url);
  return `${parsed.protocol}//${parsed.host}${parsed.pathname}`;
}

export async function accessTokenHash(token: string): Promise<string> {
  return base64url(new Uint8Array(await crypto.subtle.digest("SHA-256", encoder.encode(token))));
}

export async function signProof(
  key: ProofKey,
  method: string,
  url: string,
  options: ProofOptions = {},
): Promise<string> {
  const claims: Record<string, string | number> = {
    jti: crypto.randomUUID(),
    htm: method.toUpperCase(),
    htu: proofTarget(url),
    iat: Math.floor(Date.now() / 1000),
  };
  if (options.accessToken) claims.ath = await accessTokenHash(options.accessToken);
  if (options.nonce) claims.nonce = options.nonce;
  const input = `${encodePart({ typ: "dpop+jwt", alg: "ES256", jwk: key.jwk })}.${encodePart(claims)}`;
  const signature = await crypto.subtle.sign(
    { name: "ECDSA", hash: "SHA-256" },
    key.privateKey,
    encoder.encode(input),
  );
  return `${input}.${base64url(new Uint8Array(signature))}`;
}

export function proofNonce(response: Response): string | null {
  return response.headers.get("DPoP-Nonce");
}

export function asksForNewNonce(response: Response): boolean {
  return (
    (response.status === 400 || response.status === 401) &&
    (response.headers.get("WWW-Authenticate") ?? "").includes("use_dpop_nonce") &&
    Boolean(proofNonce(response))
  );
}
