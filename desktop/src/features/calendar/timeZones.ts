import type { SearchablePickerOption } from "@misty-ui/desktop";

/** "Los Angeles" for "America/Los_Angeles". */
export const zoneName = (zone: string) => (zone.split("/").at(-1) ?? zone).replaceAll("_", " ");

function offsetOf(zone: string): string {
  try {
    const parts = new Intl.DateTimeFormat("en-US", {
      timeZone: zone,
      timeZoneName: "shortOffset",
    }).formatToParts();
    return parts.find((part) => part.type === "timeZoneName")?.value ?? "";
  } catch {
    return "";
  }
}

let known: SearchablePickerOption[] | undefined;

/** Every time zone there is, by its city, with how far it is from GMT now. */
export function timeZoneOptions(current?: string): SearchablePickerOption[] {
  known ??= [...new Set(["UTC", ...Intl.supportedValuesOf("timeZone")])]
    .map((zone) => ({
      value: zone,
      label: zoneName(zone),
      detail: offsetOf(zone),
      keywords: [zone, zone.replaceAll("_", " ")],
    }))
    .sort((a, b) => a.label.localeCompare(b.label));
  // A computer can use an older name than those in the list.
  if (!current || known.some((option) => option.value === current)) return known;
  return [
    { value: current, label: zoneName(current), detail: offsetOf(current), keywords: [current] },
    ...known,
  ];
}
