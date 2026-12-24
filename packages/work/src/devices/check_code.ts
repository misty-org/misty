import { sha256HexSync } from "../hashes/sha256";

/**
 * What a person compares to be sure that two devices mean the same one: it stands for both of the device's keys, so a
 * server that names other keys shows another code. `misty-agents` works out the same one.
 */
export function deviceCheckCode(userPresentJkt: string, backgroundJkt = ""): string {
  const text = `misty device check v1\n${userPresentJkt.trim()}\n${backgroundJkt.trim()}`;
  return (sha256HexSync(new TextEncoder().encode(text)).slice(0, 16).match(/.{4}/g) ?? []).join(
    " ",
  );
}
