import {
  definitionById,
  portableValues,
  validPreference,
  type PreferenceValues,
  type PreferenceValue,
} from "./registry";
export interface DevicePreferencesState {
  version: 3;
  values: PreferenceValues;
}
export function initialPreferencesState(document: Record<string, unknown>): DevicePreferencesState {
  return { version: 3, values: portableValues(document) };
}
const validValues = (values: PreferenceValues): PreferenceValues =>
  Object.fromEntries(
    Object.entries(values).filter(([id, value]) => {
      const d = definitionById.get(id);
      return d && validPreference(d, value);
    }),
  );
export function savedPreferencesState(
  saved: unknown,
  document: Record<string, unknown>,
): DevicePreferencesState {
  const state = saved as Partial<DevicePreferencesState> | null | undefined;
  if (state?.version !== 3) return initialPreferencesState(document);
  return { version: 3, values: validValues(state.values ?? {}) };
}
export function effectiveValues(state: DevicePreferencesState): PreferenceValues {
  return { ...state.values };
}
export function resolveSetting(state: DevicePreferencesState, id: string) {
  const d = definitionById.get(id);
  if (!d) throw new Error("Unknown setting");
  const value = state.values[id];
  return { value: value ?? d.default, source: value === undefined ? "default" : "device" };
}
export function editPreference(
  state: DevicePreferencesState,
  id: string,
  value: PreferenceValue | undefined,
): DevicePreferencesState {
  const d = definitionById.get(id);
  if (!d || (value !== undefined && !validPreference(d, value))) throw new Error("Invalid setting");
  if (state.values[id] === value) return state;
  const values = { ...state.values };
  if (value === undefined) delete values[id];
  else values[id] = value;
  return { ...state, values };
}
