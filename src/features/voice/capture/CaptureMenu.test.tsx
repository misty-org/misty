import { act, cleanup, fireEvent, render, screen } from "@testing-library/react";
import { TooltipProvider } from "@misty/ui";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const host = vi.hoisted(() => ({ native: true, recognition: true }));

vi.mock("@/shared/platform/tauri", () => ({
  hasTauriInternals: () => host.native,
  safeTauriAssetUrl: (path: string) => path,
}));
vi.mock("@/features/voice/speech", () => ({
  useSpeechSupport: () => ({ recognition: host.recognition, speaking: true }),
}));
vi.mock("./start_capture", () => ({
  captureMicrophone: vi.fn(async () => undefined),
  captureSystemAudio: vi.fn(async () => undefined),
}));
vi.mock("./use_capture_store", async () => {
  const { create } = await import("zustand");
  return { useCaptureStore: create(() => ({ phase: "idle" })) };
});

import { CaptureMenu } from "./CaptureMenu";
import { captureMicrophone, captureSystemAudio } from "./start_capture";
import { useCaptureStore } from "./use_capture_store";

const show = () =>
  render(
    <TooltipProvider>
      <CaptureMenu />
    </TooltipProvider>,
  );

async function open() {
  fireEvent.pointerDown(screen.getByRole("button", { name: "Listen" }), {
    button: 0,
    ctrlKey: false,
    pointerType: "mouse",
  });
  await act(async () => undefined);
}

beforeEach(() => {
  host.native = true;
  host.recognition = true;
  useCaptureStore.setState({ phase: "idle" } as never);
  vi.mocked(captureMicrophone).mockClear();
  vi.mocked(captureSystemAudio).mockClear();
});

afterEach(cleanup);

describe("the listen menu", () => {
  it("is offered only in the app with speech recognition", () => {
    host.native = false;
    show();
    expect(screen.queryByRole("button", { name: "Listen" })).toBeNull();
    cleanup();
    host.native = true;
    host.recognition = false;
    show();
    expect(screen.queryByRole("button", { name: "Listen" })).toBeNull();
  });

  it("starts listening to the microphone or system audio", async () => {
    show();
    await open();
    fireEvent.click(screen.getByRole("menuitem", { name: "Microphone" }));
    expect(captureMicrophone).toHaveBeenCalled();
    await open();
    fireEvent.click(screen.getByRole("menuitem", { name: "System audio" }));
    expect(captureSystemAudio).toHaveBeenCalled();
  });

  it("can't start while already listening", () => {
    useCaptureStore.setState({ phase: "live" } as never);
    show();
    expect(screen.getByRole("button", { name: "Listen" })).toHaveProperty("disabled", true);
  });
});
