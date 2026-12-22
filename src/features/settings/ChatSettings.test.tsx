import "@/setup/settings_sections";
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { chatOptions, useChatOptions, readChatOptions } from "./chat_options";
import { useDevicePreferences as store, setSettingsStaging } from "./device-preferences/store";
import type { DevicePreferencesState } from "./device-preferences/setting_resolution";
import { projectPreferences } from "./device-preferences/registry";
import { SettingsPageScope } from "./device-preferences/SettingScope";
import { ChatSection } from "./sections/ChatSection";
import { searchSettings } from "./components/SettingsSearchResults";
const disk = vi.hoisted(() => new Map<string, DevicePreferencesState>());
vi.mock("./device-preferences/persistence", () => ({
  readState: async (scope: string) => ({ state: structuredClone(disk.get(scope) ?? null) }),
  mutateState: async (
    scope: string,
    seed: () => DevicePreferencesState,
    reduce: (state: DevicePreferencesState) => DevicePreferencesState,
  ) => {
    const next = reduce(structuredClone(disk.get(scope) ?? seed()));
    disk.set(scope, structuredClone(next));
    return next;
  },
}));
vi.mock("./preferences/use_settings_store", () => ({
  useSettingsStore: {
    getState: () => ({ applyPreferenceValues: vi.fn(), previewPreferenceValues: vi.fn() }),
  },
}));
const scope = "chat-A";
const configure = (name: string) => store.getState().configure(name, {});
function Settings() {
  const state = store((s) => s.state);
  return (
    <SettingsPageScope.Provider value={{ page: "chat", owner: "device" }}>
      <ChatSection
        document={projectPreferences({}, state?.values ?? {})}
        working={false}
        onSettingChange={(_section, key, value) => {
          if (typeof value !== "string" && typeof value !== "boolean")
            throw new Error("Invalid value");
          void store.getState().edit("app.chat." + key, value, { stage: true });
        }}
      />
    </SettingsPageScope.Provider>
  );
}

beforeEach(async () => {
  vi.stubGlobal("BroadcastChannel", undefined);
  await configure(scope);
});
afterEach(() => {
  cleanup();
  setSettingsStaging(false);
  store.getState().disconnect();
  disk.clear();
  vi.unstubAllGlobals();
});

function Consumer() {
  const options = useChatOptions();
  return <span>{options.openThreadsAtLastUserMessage ? "Last prompt" : "End of thread"}</span>;
}

it("keeps the existing defaults and indexes all chat controls for device settings search", () => {
  expect(chatOptions()).toEqual({
    workLayout: "chat",
    compactionModel: "active_session",
    sendShortcut: "enter",
    followUpBehavior: "steer",
    showSkillsInSlashMenu: false,
    imageSize: "misty",
    sideThreadOpenTarget: "panel",
    openThreadsAtLastUserMessage: false,
    toolCallVisibility: "showAll",
    screenReaderAnnouncements: "status",
  });
  expect(
    readChatOptions({
      send_shortcut: "unsupported",
      tool_call_visibility: false,
      image_size: 0,
      side_thread_open_target: "external",
    }),
  ).toEqual(chatOptions());
  for (const keyword of [
    "send shortcut",
    "queue",
    "skills",
    "resize image",
    "side chats",
    "last message",
    "zen",
    "announcements",
  ]) {
    expect(
      searchSettings(keyword).some((result) => result.page === "chat"),
      keyword,
    ).toBe(true);
  }
});
it("stages, previews, discards, saves, reloads and resets device-local reading position", async () => {
  setSettingsStaging(true);
  render(
    <>
      <Settings />
      <Consumer />
    </>,
  );
  const toggle = screen.getByRole("switch", { name: "Open threads at your last message" });
  expect(screen.getByText("End of thread")).toBeTruthy();
  fireEvent.click(toggle);
  expect(screen.getByText("Last prompt")).toBeTruthy();
  await act(async () => store.getState().discardStaged());
  expect(screen.getByText("End of thread")).toBeTruthy();
  fireEvent.click(toggle);
  await act(async () => store.getState().saveStaged());
  expect(disk.get(scope)?.values["app.chat.open_at_last_message"]).toBe(true);
  await act(async () => configure("chat-B"));
  await waitFor(() => expect(chatOptions().openThreadsAtLastUserMessage).toBe(false));
  await act(async () => configure(scope));
  expect(screen.getByText("Last prompt")).toBeTruthy();
  fireEvent.click(screen.getByLabelText("Reset Open threads at your last message to default"));
  await act(async () => store.getState().saveStaged());
  expect(disk.get(scope)?.values["app.chat.open_at_last_message"]).toBeUndefined();
});
it("saves all interaction preferences without mixing a second profile's settings", async () => {
  for (const [key, value] of Object.entries({
    work_layout: "chat",
    send_shortcut: "mod-enter-multiline",
    follow_up_behavior: "queue",
    side_thread_open_target: "main",
    image_size: "t3",
    show_skills_in_slash_menu: true,
    tool_call_visibility: "hideSuccessful",
    screen_reader_announcements: "everything",
  }))
    await store.getState().edit("app.chat." + key, value);
  const values = chatOptions();
  expect(values).toMatchObject({
    workLayout: "chat",
    sendShortcut: "mod-enter-multiline",
    followUpBehavior: "queue",
    showSkillsInSlashMenu: true,
    imageSize: "t3",
    sideThreadOpenTarget: "main",
    toolCallVisibility: "hideSuccessful",
    screenReaderAnnouncements: "everything",
  });
  await configure("chat-B");
  expect(chatOptions()).toEqual(readChatOptions({}));
  await configure(scope);
  expect(chatOptions()).toEqual(values);
  render(<Settings />);
  expect(screen.getByText("Queue")).toBeTruthy();
  expect(screen.getByText("Main view")).toBeTruthy();
  expect(screen.getByText("Hide successful")).toBeTruthy();
});
