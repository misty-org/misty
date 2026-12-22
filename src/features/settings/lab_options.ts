// T3 Code LabsSettingsPanel at 3230a8a3, MIT © 2026 T3 Tools Inc.
// An experiment is active only with this profile's explicit acknowledgement.

export function readLabOptions(raw: unknown) {
  const values = (raw ?? {}) as Record<string, unknown>;
  return {
    accepted: values.accepted === true,
    folders: values.project_folders === true,
    twoLines: values.two_line_rows === true,
  };
}
