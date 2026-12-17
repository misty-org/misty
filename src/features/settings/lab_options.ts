// T3 Code LabsSettingsPanel at 3230a8a3, MIT © 2026 T3 Tools Inc.
// An experiment is active only with this profile's explicit acknowledgement.
import { useDevicePreferences } from "./device-preferences/store";

export function readLabOptions(raw: unknown) {
  const values = (raw ?? {}) as Record<string, unknown>;
  return {
    accepted: values.accepted === true,
    folders: values.project_folders === true,
    twoLines: values.two_line_rows === true,
  };
}
export function useLabOptions() {
  const values = useDevicePreferences((state) => (state.ready ? state.state?.values : undefined));
  const options = readLabOptions({
    accepted: values?.["app.labs.accepted"],
    project_folders: values?.["app.labs.project_folders"],
    two_line_rows: values?.["app.labs.two_line_rows"],
  });
  return {
    folders: options.accepted && options.folders,
    twoLines: options.accepted && options.folders && options.twoLines,
  };
}
