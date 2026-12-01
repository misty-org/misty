import { act, cleanup, render } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({
  native: true,
  recognition: true,
  instances: [] as {
    settings: unknown;
    start: ReturnType<typeof vi.fn>;
    configure: ReturnType<typeof vi.fn>;
    dispose: ReturnType<typeof vi.fn>;
  }[],
  stopWatching: vi.fn(),
}));

vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => host.native,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("./speech", () => ({
  useSpeechSupport: () => ({ recognition: host.recognition, speaking: true }),
}));
vi.mock("./speech_models", () => ({ watchSpeechSetup: vi.fn(() => host.stopWatching) }));
vi.mock("./dictation_engine", () => ({
  DictationController: vi.fn(function (this: Record<string, unknown>, settings: unknown) {
    this.settings = settings;
    this.start = vi.fn(async () => undefined);
    this.configure = vi.fn(async () => undefined);
    this.dispose = vi.fn();
    host.instances.push(this as never);
  }),
}));

import { useSettingsStore } from "@/features/settings";
import { DictationController } from "./DictationController";
import { watchSpeechSetup } from "./speech_models";

function voice(values: Record<string, unknown>) {
  act(() =>
    useSettingsStore.setState({ settings: { path: "t", document: { voice: values } } } as never),
  );
}

beforeEach(() => {
  host.native = true;
  host.recognition = true;
  host.instances.length = 0;
  host.stopWatching.mockClear();
  vi.mocked(watchSpeechSetup).mockClear();
  voice({ dictation_shortcut: "RightOption" });
});

afterEach(cleanup);

describe("the dictation controller", () => {
  it("does nothing outside the app", () => {
    host.native = false;
    render(<DictationController />);
    expect(host.instances).toHaveLength(0);
    expect(watchSpeechSetup).not.toHaveBeenCalled();
  });

  it("starts dictation, follows setting changes and stops when unmounted", () => {
    const { unmount } = render(<DictationController />);
    expect(watchSpeechSetup).toHaveBeenCalled();
    const [controller] = host.instances;
    expect(controller?.start).toHaveBeenCalled();
    expect(controller?.settings).toMatchObject({ dictation: true, shortcut: "RightOption" });
    voice({ dictation_shortcut: "RightCommand" });
    expect(controller?.configure).toHaveBeenLastCalledWith(
      expect.objectContaining({ shortcut: "RightCommand", dictation: true }),
    );
    unmount();
    expect(controller?.dispose).toHaveBeenCalled();
    expect(host.stopWatching).toHaveBeenCalled();
  });

  it("keeps dictation off when this computer can't recognize speech", () => {
    host.recognition = false;
    render(<DictationController />);
    expect(host.instances[0]?.settings).toMatchObject({ dictation: false });
  });
});
