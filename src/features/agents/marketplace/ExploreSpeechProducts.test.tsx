import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, it, vi } from "vitest";
import { NoticeViewport, TooltipProvider } from "@misty/ui";
import type * as ExplorespeechpartsModule from "./ExploreSpeechParts";

const speech = vi.hoisted(() => ({
  hearing: [] as Array<Record<string, unknown>>,
  current: "",
  failure: undefined as string | undefined,
  remove: vi.fn(),
  listen: vi.fn(),
  open: vi.fn(),
}));

vi.mock("./ExploreSpeechParts", async (load) => ({
  ...(await load<typeof ExplorespeechpartsModule>()),
  useSpeech: () => ({
    catalog: { hearing: speech.hearing, installing: [] },
    settings: { hearingModel: speech.current },
    stateOf: () => ({ coming: undefined, downloading: false, failure: speech.failure }),
  }),
  useRemove: (_model: unknown, inUse: boolean) => ({
    remove: inUse ? null : speech.remove,
    dialog: null,
  }),
}));
vi.mock("@/features/voice", () => ({ listen: speech.listen }));
vi.mock("@/shared/platform/open_external_link", () => ({ openExternalLink: speech.open }));
vi.mock("./ListingRows", () => ({
  ActionButton: ({ action }: { action: { label: string; onClick: () => void } | null }) =>
    action ? <button onClick={action.onClick}>{action.label}</button> : null,
}));

import { SpeechSheet } from "./ExploreSpeechProducts";

const model = (over: Record<string, unknown> = {}) => ({
  id: "whisper",
  packageKey: "whisper",
  name: "Whisper small",
  maker: "OpenAI",
  source: "https://github.com/openai/whisper",
  description: "Hears many languages.",
  languages: ["en", "fr"],
  accuracy: 2,
  speed: 3,
  disk_mb: 500,
  memory_mb: 900,
  license: "MIT",
  installed: true,
  detects_language: true,
  credit: "OpenAI",
  ...over,
});

const show = (id = "whisper") =>
  render(
    <TooltipProvider>
      <SpeechSheet id={id} onClose={vi.fn()} />
      <NoticeViewport />
    </TooltipProvider>,
  );

beforeEach(() => {
  vi.clearAllMocks();
  speech.hearing = [model()];
  speech.current = "";
  speech.failure = undefined;
});
afterEach(cleanup);

it("shows nothing for a model the catalog doesn't have", () => {
  show("missing");
  expect(screen.queryByText("Whisper small")).toBeNull();
});

it("shows a downloaded model's facts with Use and Uninstall", () => {
  show();
  expect(screen.getAllByText("Whisper small").length).toBeGreaterThan(0);
  expect(screen.getByText("Hears many languages.")).toBeTruthy();
  expect(screen.getByText("Downloaded")).toBeTruthy();
  expect(screen.getByText("Fastest")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Use" })).toBeTruthy();
  fireEvent.click(screen.getByRole("button", { name: "Uninstall" }));
  expect(speech.remove).toHaveBeenCalled();
});

it("says what went wrong in place of the description, and covers every language", () => {
  speech.failure = "The download stopped.";
  speech.hearing = [
    model({ languages: ["*"], installed: false, detects_language: false, credit: "" }),
  ];
  show();
  expect(screen.getByText("The download stopped.")).toBeTruthy();
  expect(screen.getByText("Over 1,600 languages")).toBeTruthy();
  expect(screen.getByText("No, set it in Settings")).toBeTruthy();
  expect(screen.getByRole("button", { name: "Get" })).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Uninstall" })).toBeNull();
});

it("lets the person try the model in use, showing what it heard", async () => {
  speech.current = "whisper";
  let hear: (event: { text: string; error?: string }) => void = () => undefined;
  const stop = vi.fn(async () => undefined);
  speech.listen.mockImplementation(async (listener: typeof hear) => {
    hear = listener;
    return { stop };
  });
  show();
  expect(screen.getByText("In use")).toBeTruthy();
  expect(screen.queryByRole("button", { name: "Uninstall" })).toBeNull();
  fireEvent.click(screen.getByRole("button", { name: "Listen" }));
  await waitFor(() => expect(speech.listen).toHaveBeenCalled());
  act(() => hear({ text: "Hello there" }));
  expect(screen.getByText("Hello there")).toBeTruthy();
  act(() => hear({ text: "", error: "Microphone muted" }));
  await waitFor(() => expect(document.body.textContent).toContain("Microphone muted"));
  fireEvent.click(screen.getByRole("button", { name: "Stop" }));
  await waitFor(() => expect(stop).toHaveBeenCalled());
  expect(screen.getByRole("button", { name: "Listen" })).toBeTruthy();
});

it("says when the microphone can't start", async () => {
  speech.current = "whisper";
  speech.listen.mockRejectedValue(new Error("No microphone"));
  show();
  fireEvent.click(screen.getByRole("button", { name: "Listen" }));
  await waitFor(() => expect(document.body.textContent).toMatch(/No microphone|couldn't start/));
  expect(screen.getByRole("button", { name: "Listen" })).toBeTruthy();
});
