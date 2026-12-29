import { invoke } from "@/native/invoke";
import { LocalToolRejected } from "./host";

const localSuffixes = [
  ".local",
  ".lan",
  ".home",
  ".internal",
  ".intranet",
  ".corp",
  ".home.arpa",
  ".localhost",
  ".test",
];

function hostToCheck(raw: string): string | null {
  let host: string;
  try {
    host = new URL(raw.trim()).hostname.toLowerCase().replace(/\.$/, "");
  } catch {
    return null;
  }
  const address = /^\d{1,3}(\.\d{1,3}){3}$/.test(host) || host.startsWith("[");
  if (!host || address || !host.includes(".")) return null;
  return localSuffixes.some((suffix) => host.endsWith(suffix)) ? null : host;
}

export async function addressWithoutHost(raw: string) {
  const host = hostToCheck(raw);
  if (!host) return;
  const missing = await invoke<boolean>("agent_host_missing", { host }).catch(() => false);
  if (missing) {
    throw new LocalToolRejected(
      "invalid_request",
      `${host} does not exist, so the address is wrong and nothing was opened. Find the site's ` +
        `real address by searching for its name, then open that. If the site itself is gone (renamed, ` +
        `merged into another, shut down), do not retry other spellings of the same address: search ` +
        `for where its coverage lives now, open that, and say so in your answer.`,
    );
  }
}
