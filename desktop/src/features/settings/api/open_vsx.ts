import {
  importVsixFile,
  type NamedThemeDefinition,
} from "@/features/settings/preferences/theme_catalog";

/** Fetches and imports themes from Open VSX by `<namespace>.<extension>` or Open VSX URL. */
export async function importFromOpenVsx(query: string): Promise<NamedThemeDefinition[]> {
  const cleaned = query
    .trim()
    .replace(/^https?:\/\/open-vsx\.org\/extension\//i, "")
    .replace(/\/$/, "");
  const parts = cleaned.includes("/") ? cleaned.split("/") : cleaned.split(".");
  if (parts.length < 2 || !parts[0] || !parts[1]) {
    throw new Error('Enter an Open VSX extension ID like "dracula-theme.theme-dracula" or URL.');
  }
  const metaRes = await fetch(
    `https://open-vsx.org/api/${encodeURIComponent(parts[0])}/${encodeURIComponent(parts[1])}`,
  );
  if (!metaRes.ok) throw new Error(`Open VSX lookup failed (${metaRes.status}).`);
  const meta = (await metaRes.json()) as {
    displayName?: string;
    files?: { download?: string };
  };
  const downloadUrl = meta.files?.download;
  if (!downloadUrl) throw new Error("Open VSX extension has no downloadable .vsix package.");
  const vsixRes = await fetch(downloadUrl);
  if (!vsixRes.ok) throw new Error(`Could not download .vsix (${vsixRes.status}).`);
  const blob = await vsixRes.blob();
  const file = new File([blob], `${parts[0]}.${parts[1]}.vsix`);
  return importVsixFile(file);
}
