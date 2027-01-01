import { disk } from "@features/files/access";
import { createDeviceSetting } from "@shared/lib/deviceSetting";

const GB = 1024 * 1024 * 1024;
export const versionChoices = [
  { value: "1", label: "1 GB" },
  { value: "5", label: "5 GB" },
  { value: "10", label: "10 GB" },
  { value: "25", label: "25 GB" },
  { value: "none", label: "No limit" },
];

export const useSavedVersionsChoice = createDeviceSetting<string>({
  scope: "files-versions-choice",
  defaults: "10",
  normalize: (stored) =>
    typeof stored === "string" && versionChoices.some((item) => item.value === stored)
      ? stored
      : "10",
});

/** Sets how much room earlier versions may take. */
export async function chooseVersionsLimit(value: string) {
  await disk.setVersionsLimit(value === "none" ? null : Number(value) * GB);
  useSavedVersionsChoice.getState().set(value);
}
