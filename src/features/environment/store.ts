import { create } from "zustand";
import { accountGlobalKey, createDeviceSettingMap } from "@/shared/lib/device_setting_map";
import type {
  EnvironmentPreset,
  EnvironmentSpec,
  SessionEnvironmentOverride,
  WorkspaceEnvironmentOverride,
} from "./types";

interface EnvironmentPersistedState {
  presets: EnvironmentPreset[];
  workspaceOverrides: Record<string, WorkspaceEnvironmentOverride>;
  sessionOverrides: Record<string, SessionEnvironmentOverride>;
}

const EMPTY_PERSISTED: EnvironmentPersistedState = {
  presets: [],
  workspaceOverrides: {},
  sessionOverrides: {},
};

const envStorage = createDeviceSettingMap<EnvironmentPersistedState>({
  scope: "misty.environment.v1",
  keyOf: accountGlobalKey,
  normalize: (raw) => {
    if (!raw || typeof raw !== "object") return undefined;
    const obj = raw as Partial<EnvironmentPersistedState>;
    return {
      presets: Array.isArray(obj.presets) ? obj.presets : [],
      workspaceOverrides:
        obj.workspaceOverrides && typeof obj.workspaceOverrides === "object"
          ? obj.workspaceOverrides
          : {},
      sessionOverrides:
        obj.sessionOverrides && typeof obj.sessionOverrides === "object"
          ? obj.sessionOverrides
          : {},
    };
  },
});

interface EnvironmentStoreState {
  scope: string;
  presets: EnvironmentPreset[];
  workspaceOverrides: Record<string, WorkspaceEnvironmentOverride>;
  sessionOverrides: Record<string, SessionEnvironmentOverride>;
  loadScope: (scope: string) => void;
  upsertPreset: (preset: Omit<EnvironmentPreset, "revision" | "updatedAt"> & { revision?: number }) => EnvironmentPreset;
  deletePreset: (presetId: string) => void;
  setWorkspacePreset: (workspaceId: string, presetId: string | null) => void;
  patchWorkspaceOverride: (workspaceId: string, patch: Partial<EnvironmentSpec>) => void;
  resetWorkspaceField: (workspaceId: string, field: keyof EnvironmentSpec) => void;
  setSessionDevice: (sessionId: string, deviceId: string | undefined) => void;
  patchSessionOverride: (sessionId: string, patch: Partial<EnvironmentSpec>) => void;
  resetSessionField: (sessionId: string, field: keyof EnvironmentSpec) => void;
  resetAllSessionOverrides: (sessionId: string) => void;
  replaceSyncedEnvironment: (
    presets: readonly EnvironmentPreset[],
    workspaceOverrides: readonly WorkspaceEnvironmentOverride[],
  ) => void;
}

function persist(state: Pick<EnvironmentStoreState, "scope" | "presets" | "workspaceOverrides" | "sessionOverrides">) {
  if (!state.scope) return;
  envStorage.set(state.scope, () => ({
    presets: state.presets,
    workspaceOverrides: state.workspaceOverrides,
    sessionOverrides: state.sessionOverrides,
  }));
}

export const useEnvironmentStore = create<EnvironmentStoreState>((set, get) => ({
  scope: "",
  presets: [],
  workspaceOverrides: {},
  sessionOverrides: {},

  loadScope(scope) {
    const saved = envStorage.get(scope) ?? EMPTY_PERSISTED;
    set({
      scope,
      presets: saved.presets,
      workspaceOverrides: saved.workspaceOverrides,
      sessionOverrides: saved.sessionOverrides,
    });
  },

  upsertPreset(input) {
    const existing = get().presets.find((p) => p.presetId === input.presetId);
    const next: EnvironmentPreset = {
      presetId: input.presetId,
      name: input.name.trim() || "Untitled environment",
      ...(input.description ? { description: input.description } : {}),
      spec: { ...input.spec },
      revision: (existing?.revision ?? 0) + 1,
      updatedAt: Date.now(),
    };
    const presets = existing
      ? get().presets.map((p) => (p.presetId === next.presetId ? next : p))
      : [...get().presets, next];
    set({ presets });
    persist({ ...get(), presets });
    return next;
  },

  deletePreset(presetId) {
    const presets = get().presets.filter((p) => p.presetId !== presetId);
    const workspaceOverrides = { ...get().workspaceOverrides };
    for (const [wsId, ov] of Object.entries(workspaceOverrides)) {
      if (ov.presetId === presetId) {
        workspaceOverrides[wsId] = { ...ov, presetId: null, updatedAt: Date.now() };
      }
    }
    set({ presets, workspaceOverrides });
    persist({ ...get(), presets, workspaceOverrides });
  },

  setWorkspacePreset(workspaceId, presetId) {
    const prev = get().workspaceOverrides[workspaceId];
    const next: WorkspaceEnvironmentOverride = {
      workspaceId,
      presetId,
      spec: prev?.spec ?? {},
      ...(prev?.listDeltas ? { listDeltas: prev.listDeltas } : {}),
      updatedAt: Date.now(),
    };
    const workspaceOverrides = { ...get().workspaceOverrides, [workspaceId]: next };
    set({ workspaceOverrides });
    persist({ ...get(), workspaceOverrides });
  },

  patchWorkspaceOverride(workspaceId, patch) {
    const prev = get().workspaceOverrides[workspaceId];
    const next: WorkspaceEnvironmentOverride = {
      workspaceId,
      presetId: prev?.presetId ?? null,
      spec: { ...(prev?.spec ?? {}), ...patch },
      ...(prev?.listDeltas ? { listDeltas: prev.listDeltas } : {}),
      updatedAt: Date.now(),
    };
    const workspaceOverrides = { ...get().workspaceOverrides, [workspaceId]: next };
    set({ workspaceOverrides });
    persist({ ...get(), workspaceOverrides });
  },

  resetWorkspaceField(workspaceId, field) {
    const prev = get().workspaceOverrides[workspaceId];
    if (!prev) return;
    const nextSpec = { ...prev.spec };
    delete nextSpec[field];
    const next: WorkspaceEnvironmentOverride = {
      ...prev,
      spec: nextSpec,
      updatedAt: Date.now(),
    };
    const workspaceOverrides = { ...get().workspaceOverrides, [workspaceId]: next };
    set({ workspaceOverrides });
    persist({ ...get(), workspaceOverrides });
  },

  setSessionDevice(sessionId, deviceId) {
    const prev = get().sessionOverrides[sessionId];
    const next: SessionEnvironmentOverride = {
      sessionId,
      ...(deviceId ? { deviceId } : {}),
      spec: prev?.spec ?? {},
      ...(prev?.listDeltas ? { listDeltas: prev.listDeltas } : {}),
      updatedAt: Date.now(),
    };
    const sessionOverrides = { ...get().sessionOverrides, [sessionId]: next };
    set({ sessionOverrides });
    persist({ ...get(), sessionOverrides });
  },

  patchSessionOverride(sessionId, patch) {
    const prev = get().sessionOverrides[sessionId];
    const next: SessionEnvironmentOverride = {
      sessionId,
      ...(prev?.deviceId ? { deviceId: prev.deviceId } : {}),
      spec: { ...(prev?.spec ?? {}), ...patch },
      ...(prev?.listDeltas ? { listDeltas: prev.listDeltas } : {}),
      updatedAt: Date.now(),
    };
    const sessionOverrides = { ...get().sessionOverrides, [sessionId]: next };
    set({ sessionOverrides });
    persist({ ...get(), sessionOverrides });
  },

  resetSessionField(sessionId, field) {
    const prev = get().sessionOverrides[sessionId];
    if (!prev) return;
    const nextSpec = { ...prev.spec };
    delete nextSpec[field];
    const next: SessionEnvironmentOverride = {
      ...prev,
      spec: nextSpec,
      updatedAt: Date.now(),
    };
    const sessionOverrides = { ...get().sessionOverrides, [sessionId]: next };
    set({ sessionOverrides });
    persist({ ...get(), sessionOverrides });
  },

  resetAllSessionOverrides(sessionId) {
    const sessionOverrides = { ...get().sessionOverrides };
    delete sessionOverrides[sessionId];
    set({ sessionOverrides });
    persist({ ...get(), sessionOverrides });
  },

  replaceSyncedEnvironment(presets, workspaceOverridesList) {
    const workspaceOverrides: Record<string, WorkspaceEnvironmentOverride> = {};
    for (const ov of workspaceOverridesList) {
      if (ov && typeof ov.workspaceId === "string" && ov.workspaceId) {
        workspaceOverrides[ov.workspaceId] = ov;
      }
    }
    set({ presets: [...presets], workspaceOverrides });
    persist({ ...get(), presets: [...presets], workspaceOverrides });
  },
}));
