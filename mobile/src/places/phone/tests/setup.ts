import { vi } from "vitest";

// What tests get in place of the phone's own parts. A test that needs more of one says so itself.
Object.assign(globalThis, { __DEV__: false });
vi.mock("react-native", () => ({
  Platform: { OS: "ios", select: <T>(choices: { ios?: T; default?: T }) => choices.ios ?? choices.default },
  AppState: { currentState: "active", addEventListener: () => ({ remove: () => undefined }) },
  Linking: {},
  PermissionsAndroid: {},
}));
vi.mock("expo", () => ({ requireOptionalNativeModule: () => null, requireNativeView: () => () => null }));
vi.mock("expo-asset", () => ({ Asset: { fromModule: () => ({ downloadAsync: async () => undefined, localUri: null, uri: "" }) } }));
vi.mock("expo-file-system", () => import("../../tests/phone_files"));
