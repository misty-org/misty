// Gemini runs through the signed-in local CLI. Its session owns the model,
// credentials and effort. Never infer support from another CLI on PATH.
export const geminiMinimum = "0.68.0";
export const geminiRequirement = "Requires Gemini CLI " + geminiMinimum + " or newer";
export const geminiSignIn =
  "Run gemini in Terminal to sign in. Misty uses the CLI’s default model.";

export function supportedGemini(version: string | null | undefined): boolean {
  // Mirror engines/gemini.rs::supported, including its u32 bounds.
  if (typeof version !== "string") return false;
  const match = /^v?(\d+)\.(\d+)\.(\d+)$/.exec(version.trim());
  if (!match) return false;
  const components = match.slice(1).map(Number);
  if (components.some((n) => n > 0xffffffff)) return false;
  const minimum = geminiMinimum.split(".").map(Number);
  for (const [index, value] of components.entries()) {
    if (value !== minimum[index]) return value > minimum[index];
  }
  return true;
}

export function officialGemini(
  channels: readonly {
    engine: string;
    enabled: boolean;
    current?: string | null;
    channels?: unknown[];
  }[],
): boolean {
  const rows = channels.filter(({ engine }) => engine === "gemini");
  const row = rows[0];
  return (
    rows.length === 1 &&
    row.enabled === true &&
    (row.current === null ||
      row.current === "" ||
      row.current === "__local_settings_json__" ||
      row.current === "__local_config_toml__") &&
    Array.isArray(row.channels) &&
    row.channels.length === 0
  );
}
