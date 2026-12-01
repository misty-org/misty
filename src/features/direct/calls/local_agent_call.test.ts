import { afterEach, beforeEach, expect, it, vi } from "vitest";

vi.mock("@/shared/platform/native_invoke", () => ({
  invoke: vi.fn(() => new Promise(() => undefined)),
}));
vi.mock("@/native/invoke", () => ({ invoke: vi.fn(() => Promise.resolve()) }));
const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", async (original) => ({ ...(await original<object>()), notify: ui.notify }));
const sounds = vi.hoisted(() => ({ playCallSound: vi.fn() }));
vi.mock("./call_sounds", () => sounds);

interface FakeTurn {
  said?: string;
  options: {
    conversationId?: string;
    frames?: { picture: Blob; of: string }[];
    onSentence(sentence: string): void;
  };
  where?: string;
  stop: ReturnType<typeof vi.fn>;
  finish(): void;
  fail(reason: unknown): void;
}

const agents = vi.hoisted(() => {
  const turns: FakeTurn[] = [];
  const make = (extra: Partial<FakeTurn>, options: FakeTurn["options"]) => {
    let finish!: () => void;
    let fail!: (reason: unknown) => void;
    const finished = new Promise<void>((resolve, reject) => {
      finish = resolve;
      fail = reject;
    });
    const turn = { ...extra, options, stop: vi.fn(), finish, fail } as FakeTurn;
    turns.push(turn);
    return { finished, stop: turn.stop };
  };
  return {
    turns,
    agentCallGreeting: vi.fn((_agent: unknown, where: string, options: FakeTurn["options"]) =>
      make({ where }, options),
    ),
    agentCallTurn: vi.fn((_agent: unknown, said: string, options: FakeTurn["options"]) =>
      make({ said }, options),
    ),
  };
});
vi.mock("@/features/agents", () => ({
  agentCallGreeting: agents.agentCallGreeting,
  agentCallTurn: agents.agentCallTurn,
}));

interface FakeSession {
  onEvent(event: unknown): void;
  mic: ReturnType<typeof vi.fn>;
  push: ReturnType<typeof vi.fn>;
  reset: ReturnType<typeof vi.fn>;
  remove: ReturnType<typeof vi.fn>;
  stop: ReturnType<typeof vi.fn>;
}

const voice = vi.hoisted(() => {
  const sessions: FakeSession[] = [];
  return {
    sessions,
    hear: vi.fn(async (onEvent: (event: unknown) => void) => {
      const session = {
        onEvent,
        mic: vi.fn(() => Promise.resolve()),
        push: vi.fn(),
        reset: vi.fn(),
        remove: vi.fn(),
        stop: vi.fn(() => Promise.resolve()),
      };
      sessions.push(session);
      return session;
    }),
    renderSpeech: vi.fn((text: string) => Promise.resolve({ pcm: `pcm:${text}`, rate: 24_000 })),
    warmVoiceModel: vi.fn(() => Promise.resolve()),
  };
});
vi.mock("@/features/voice", async () => ({
  ...voice,
  useSavedInputDevice: (await import("@/features/voice/input_device")).useSavedInputDevice,
}));

interface FakeVoice {
  onIdle(): void;
  open: ReturnType<typeof vi.fn>;
  speak: ReturnType<typeof vi.fn>;
  hush: ReturnType<typeof vi.fn>;
  deafen: ReturnType<typeof vi.fn>;
  close: ReturnType<typeof vi.fn>;
}

const voices = vi.hoisted(() => ({
  made: [] as FakeVoice[],
  open: () => Promise.resolve() as Promise<void>,
}));
vi.mock("./agent_voice", () => ({
  AgentVoice: class {
    open = vi.fn(() => voices.open());
    speak = vi.fn(() => Promise.resolve());
    hush = vi.fn();
    deafen = vi.fn();
    close = vi.fn(() => Promise.resolve());
    constructor(
      _room: unknown,
      _id: string,
      readonly onIdle: () => void,
    ) {
      voices.made.push(this as unknown as FakeVoice);
    }
  },
}));

import type { AgentProfile } from "@/shared/schemas";
import { savedCallDevice, useSavedCallAudio } from "./call_devices";
import { LocalAgentCall } from "./local_agent_call";

const agent = { id: "ag_1", name: "Scout", voice: "qwen-ryan" } as AgentProfile;
const calls: LocalAgentCall[] = [];

function startCall(sees = false) {
  const ended = vi.fn();
  const call = new LocalAgentCall(agent, "conv_1", sees, ended);
  calls.push(call);
  const changes = vi.fn();
  call.subscribe(changes);
  return { call, ended, changes };
}

const flush = () => new Promise((resolve) => setTimeout(resolve, 0));

function track() {
  return { stop: vi.fn(), addEventListener: vi.fn() };
}

function stream(...tracks: ReturnType<typeof track>[]) {
  return { getTracks: () => tracks, getVideoTracks: () => tracks } as unknown as MediaStream;
}

const media = {
  getUserMedia: vi.fn(),
  getDisplayMedia: vi.fn(),
};

beforeEach(() => {
  agents.turns.length = 0;
  voice.sessions.length = 0;
  voices.made.length = 0;
  voices.open = () => Promise.resolve();
  useSavedCallAudio.setState({ value: { muted: false, deafened: false } });
  savedCallDevice.videoinput.setState({ value: "" });
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: media });
});

afterEach(() => {
  for (const call of calls.splice(0)) call.end();
  vi.clearAllMocks();
  Object.defineProperty(navigator, "mediaDevices", { configurable: true, value: undefined });
});

async function opened(sees = false) {
  const started = startCall(sees);
  await started.call.open(false);
  return started;
}

it("picks up by greeting the person and listening to their microphone", async () => {
  const { call } = await opened();
  expect(agents.agentCallGreeting).toHaveBeenCalledWith(
    agent,
    "alone",
    expect.objectContaining({ conversationId: "conv_1" }),
  );
  expect(voice.sessions).toHaveLength(1);
  expect(voice.sessions[0].mic).toHaveBeenCalledWith("me");
  expect(sounds.playCallSound).toHaveBeenCalledWith("join");
  expect(call.current()).toMatchObject({ state: "thinking", micOn: true, deafened: false });
});

it("speaks its greeting, says it is working until the turn ends, then listens", async () => {
  const { call } = await opened();
  const greeting = agents.turns[0];
  greeting.options.onSentence("Hi there.");
  await flush();
  expect(voice.renderSpeech).toHaveBeenCalledWith("Hi there.", "qwen-ryan");
  expect(voices.made[0].speak).toHaveBeenCalledWith("pcm:Hi there.", 24_000);
  expect(call.current().state).toBe("speaking");
  voices.made[0].onIdle();
  expect(call.current().state).toBe("working");
  expect(voice.sessions[0].reset).toHaveBeenCalledWith("me");
  greeting.finish();
  await flush();
  expect(call.current().state).toBe("listening");
});

it("waits for the voice to finish before listening when the turn ends while speaking", async () => {
  const { call } = await opened();
  agents.turns[0].options.onSentence("Hello.");
  await flush();
  agents.turns[0].finish();
  await flush();
  expect(call.current().state).toBe("speaking");
  voices.made[0].onIdle();
  expect(call.current().state).toBe("listening");
  voices.made[0].onIdle();
  expect(call.current().state).toBe("listening");
});

it("answers what it hears, cutting a greeting short", async () => {
  const { call } = await opened();
  const greeting = agents.turns[0];
  const session = voice.sessions[0];
  session.onEvent({ kind: "started", input: "me" });
  expect(call.current().hearing).toBe(true);
  session.onEvent({ kind: "stopped", input: "me" });
  expect(call.current().hearing).toBe(false);
  session.onEvent({ kind: "heard", input: "me", text: "   " });
  expect(agents.agentCallTurn).not.toHaveBeenCalled();
  session.onEvent({ kind: "heard", input: "me", text: "What's on today?" });
  await flush();
  expect(greeting.stop).toHaveBeenCalled();
  expect(agents.agentCallTurn).toHaveBeenCalledWith(
    agent,
    "What's on today?",
    expect.objectContaining({ conversationId: "conv_1", frames: [] }),
  );
  expect(call.current().state).toBe("thinking");
  session.onEvent({ kind: "heard", input: "me", text: "And tomorrow?" });
  await flush();
  expect(agents.agentCallTurn).toHaveBeenCalledTimes(1);
});

it("ignores what it hears while it speaks", async () => {
  const { call } = await opened();
  agents.turns[0].options.onSentence("Hello.");
  await flush();
  const session = voice.sessions[0];
  session.onEvent({ kind: "started", input: "me" });
  session.onEvent({ kind: "heard", input: "me", text: "stop" });
  expect(call.current().hearing).toBe(false);
  expect(agents.agentCallTurn).not.toHaveBeenCalled();
});

it("says once when it can't hear the person", async () => {
  await opened();
  voice.sessions[0].onEvent({ kind: "failed", error: "  " });
  voice.sessions[0].onEvent({ kind: "failed", error: "Mic gone" });
  expect(ui.notify).toHaveBeenCalledTimes(1);
  expect(ui.notify).toHaveBeenCalledWith({
    message: "Scout can’t hear you in this call.",
    tone: "error",
  });
});

it("stops listening while muted and listens again when unmuted", async () => {
  const { call } = await opened();
  call.toggleMic();
  expect(useSavedCallAudio.getState().value.muted).toBe(true);
  expect(call.current()).toMatchObject({ micOn: false, hearing: false });
  expect(voice.sessions[0].stop).toHaveBeenCalled();
  expect(sounds.playCallSound).toHaveBeenCalledWith("mute");
  call.toggleMic();
  await flush();
  expect(call.current().micOn).toBe(true);
  expect(sounds.playCallSound).toHaveBeenCalledWith("unmute");
  expect(voice.sessions).toHaveLength(2);
  expect(voice.sessions[1].mic).toHaveBeenCalledWith("me");
});

it("says why when the microphone can't be listened to after unmuting", async () => {
  useSavedCallAudio.setState({ value: { muted: true, deafened: false } });
  const { call } = await opened();
  expect(voice.sessions).toHaveLength(0);
  voice.hear.mockImplementationOnce(async () => {
    throw new Error("No microphone");
  });
  call.toggleMic();
  await flush();
  expect(ui.notify).toHaveBeenCalledWith({ message: "No microphone", tone: "error" });
});

it("drops a listening session whose microphone fails to open", async () => {
  useSavedCallAudio.setState({ value: { muted: true, deafened: false } });
  const { call } = await opened();
  voice.hear.mockImplementationOnce(async (onEvent) => {
    const session = {
      onEvent,
      mic: vi.fn(() => Promise.reject(new Error("busy"))),
      push: vi.fn(),
      reset: vi.fn(),
      remove: vi.fn(),
      stop: vi.fn(() => Promise.reject(new Error("gone"))),
    };
    voice.sessions.push(session);
    return session;
  });
  call.toggleMic();
  await flush();
  expect(voice.sessions[0].stop).toHaveBeenCalled();
  expect(ui.notify).toHaveBeenCalledWith({ message: "busy", tone: "error" });
});

it("deafens the agent's voice on this computer", async () => {
  const { call } = await opened();
  call.toggleDeafen();
  expect(voices.made[0].deafen).toHaveBeenLastCalledWith(true);
  expect(call.current().deafened).toBe(true);
  expect(sounds.playCallSound).toHaveBeenCalledWith("mute");
  call.toggleDeafen();
  expect(voices.made[0].deafen).toHaveBeenLastCalledWith(false);
  expect(call.current().deafened).toBe(false);
});

it("starts deafened and muted as the person last left calls", async () => {
  useSavedCallAudio.setState({ value: { muted: true, deafened: true } });
  const { call } = startCall();
  expect(call.current()).toMatchObject({ micOn: false, deafened: true, state: "connecting" });
  expect(voices.made[0].deafen).toHaveBeenCalledWith(true);
  useSavedCallAudio.setState({ value: { muted: true, deafened: false } });
  expect(sounds.playCallSound).not.toHaveBeenCalled();
  expect(call.current().deafened).toBe(false);
});

it("ends with a notice when the agent's voice can't open", async () => {
  voices.open = () => Promise.reject(new Error("No voice model"));
  const { call, ended } = startCall();
  await call.open(false);
  expect(ui.notify).toHaveBeenCalledWith({ message: "No voice model", tone: "error" });
  expect(ended).toHaveBeenCalled();
  expect(sounds.playCallSound).toHaveBeenCalledWith("leave");
  expect(voice.sessions).toHaveLength(0);
});

it("names the agent when the call fails for no stated reason", async () => {
  voices.open = () => Promise.reject({ odd: true });
  const { call } = startCall();
  await call.open(false);
  expect(ui.notify).toHaveBeenCalledWith({
    message: "The call with Scout couldn’t start.",
    tone: "error",
  });
});

it("hangs up once, stopping its turn, voice and hearing", async () => {
  const { call, ended, changes } = await opened();
  call.end();
  call.end();
  expect(ended).toHaveBeenCalledTimes(1);
  expect(agents.turns[0].stop).toHaveBeenCalled();
  expect(voices.made[0].hush).toHaveBeenCalled();
  expect(voices.made[0].close).toHaveBeenCalled();
  expect(voice.sessions[0].stop).toHaveBeenCalled();
  changes.mockClear();
  useSavedCallAudio.setState({ value: { muted: true, deafened: true } });
  expect(changes).not.toHaveBeenCalled();
});

it("lets go if hung up before the voice opened", async () => {
  let open!: () => void;
  voices.open = () => new Promise<void>((resolve) => (open = resolve));
  const { call } = startCall();
  const opening = call.open(false);
  call.end();
  open();
  await opening;
  expect(sounds.playCallSound).not.toHaveBeenCalledWith("join");
  expect(voice.sessions).toHaveLength(0);
});

it("stops a turn on request and goes back to listening", async () => {
  const { call } = await opened();
  call.stopTurn();
  expect(agents.turns[0].stop).toHaveBeenCalled();
  expect(voices.made[0].hush).toHaveBeenCalled();
  expect(call.current().state).toBe("listening");
  call.stopTurn();
  expect(agents.turns[0].stop).toHaveBeenCalledTimes(1);
});

it("says when a turn fails or a sentence can't be spoken", async () => {
  const { call } = await opened();
  call.stopTurn();
  voice.sessions[0].onEvent({ kind: "heard", input: "me", text: "Hello" });
  await flush();
  const turn = agents.turns[1];
  voice.renderSpeech.mockReturnValueOnce(Promise.reject(new Error("no voice")));
  turn.options.onSentence("Sure.");
  await flush();
  expect(ui.notify).toHaveBeenCalledWith({ message: "Scout couldn’t speak that.", tone: "error" });
  turn.fail(new Error("Engine stopped"));
  await flush();
  expect(ui.notify).toHaveBeenCalledWith({ message: "Engine stopped", tone: "error" });
  expect(call.current().state).toBe("listening");
});

it("names the agent when a turn fails without a message", async () => {
  await opened();
  agents.turns[0].fail("nope");
  await flush();
  expect(ui.notify).toHaveBeenCalledWith({ message: "Scout couldn’t finish that.", tone: "error" });
});

it("drops sentences from a turn that was stopped", async () => {
  const { call } = await opened();
  const greeting = agents.turns[0];
  call.stopTurn();
  greeting.options.onSentence("Too late.");
  greeting.fail(new Error("stopped"));
  await flush();
  expect(voice.renderSpeech).not.toHaveBeenCalled();
  expect(ui.notify).not.toHaveBeenCalled();
});

it("shows the camera to an agent that sees, and turns it off again", async () => {
  const camera = track();
  media.getUserMedia.mockResolvedValue(stream(camera));
  savedCallDevice.videoinput.setState({ value: "cam-2" });
  const { call } = startCall(true);
  await call.open(true);
  expect(media.getUserMedia).toHaveBeenCalledWith({ video: { deviceId: "cam-2" } });
  expect(call.current().camera).not.toBeNull();
  await call.toggleCamera();
  expect(camera.stop).toHaveBeenCalled();
  expect(call.current().camera).toBeNull();
});

it("never opens the camera or screen for an agent that can't see", async () => {
  const { call } = await opened(false);
  await call.toggleCamera();
  await call.toggleScreen();
  expect(media.getUserMedia).not.toHaveBeenCalled();
  expect(media.getDisplayMedia).not.toHaveBeenCalled();
});

it("says when the camera can't be turned on", async () => {
  media.getUserMedia.mockRejectedValue(new Error("denied"));
  const { call } = await opened(true);
  await call.toggleCamera();
  expect(ui.notify).toHaveBeenCalledWith({
    message: "Your camera couldn’t be turned on.",
    tone: "error",
  });
});

it("switches to a newly picked camera while it is on", async () => {
  const first = track();
  const second = track();
  media.getUserMedia.mockResolvedValueOnce(stream(first)).mockResolvedValueOnce(stream(second));
  const { call } = await opened(true);
  await call.toggleCamera();
  savedCallDevice.videoinput.setState({ value: "cam-9" });
  await flush();
  expect(first.stop).toHaveBeenCalled();
  expect(media.getUserMedia).toHaveBeenLastCalledWith({ video: { deviceId: "cam-9" } });
  expect(call.current().camera).not.toBeNull();
});

it("stops a camera that arrives after hanging up", async () => {
  const camera = track();
  let give!: (value: MediaStream) => void;
  media.getUserMedia.mockReturnValue(new Promise((resolve) => (give = resolve)));
  const { call } = await opened(true);
  const turning = call.toggleCamera();
  call.end();
  give(stream(camera));
  await turning;
  expect(camera.stop).toHaveBeenCalled();
});

it("shares the screen until the person or the system stops it", async () => {
  const shared = track();
  media.getDisplayMedia.mockResolvedValue(stream(shared));
  const { call } = await opened(true);
  await call.toggleScreen();
  expect(media.getDisplayMedia).toHaveBeenCalledWith({ video: true, audio: false });
  expect(call.current().screen).not.toBeNull();
  const ended = shared.addEventListener.mock.calls[0][1] as () => void;
  ended();
  expect(call.current().screen).toBeNull();
  await call.toggleScreen();
  await call.toggleScreen();
  expect(shared.stop).toHaveBeenCalled();
  expect(call.current().screen).toBeNull();
  media.getDisplayMedia.mockRejectedValueOnce(new Error("cancelled"));
  await call.toggleScreen();
  expect(call.current().screen).toBeNull();
});

it("stops a screen that arrives after hanging up", async () => {
  const shared = track();
  let give!: (value: MediaStream) => void;
  media.getDisplayMedia.mockReturnValue(new Promise((resolve) => (give = resolve)));
  const { call } = await opened(true);
  const sharing = call.toggleScreen();
  call.end();
  give(stream(shared));
  await sharing;
  expect(shared.stop).toHaveBeenCalled();
});

it("hands the agent a picture of what it is shown when answering", async () => {
  const play = vi.spyOn(HTMLMediaElement.prototype, "play").mockResolvedValue(undefined);
  vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => undefined);
  Object.defineProperty(HTMLVideoElement.prototype, "videoWidth", {
    configurable: true,
    get: () => 3200,
  });
  Object.defineProperty(HTMLVideoElement.prototype, "videoHeight", {
    configurable: true,
    get: () => 1600,
  });
  const drawImage = vi.fn();
  vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
    drawImage,
  } as unknown as CanvasRenderingContext2D);
  const picture = new Blob(["jpeg"]);
  vi.spyOn(HTMLCanvasElement.prototype, "toBlob").mockImplementation((done) => done(picture));
  media.getUserMedia.mockResolvedValue(stream(track()));
  media.getDisplayMedia.mockResolvedValue(stream(track()));
  try {
    const { call } = await opened(true);
    call.stopTurn();
    await call.toggleCamera();
    await call.toggleScreen();
    voice.sessions[0].onEvent({ kind: "heard", input: "me", text: "What is this?" });
    await vi.waitFor(() => expect(agents.agentCallTurn).toHaveBeenCalled());
    const options = agents.turns[1].options;
    expect(options.frames?.map((frame) => frame.of)).toEqual(["screen", "camera"]);
    expect(options.frames?.[0].picture).toBe(picture);
    expect(drawImage).toHaveBeenCalledWith(expect.anything(), 0, 0, 1600, 800);
    expect(play).toHaveBeenCalled();
  } finally {
    delete (HTMLVideoElement.prototype as unknown as Record<string, unknown>).videoWidth;
    delete (HTMLVideoElement.prototype as unknown as Record<string, unknown>).videoHeight;
  }
});

it("answers without a picture when the camera can't be read", async () => {
  vi.spyOn(HTMLMediaElement.prototype, "play").mockRejectedValue(new Error("no"));
  vi.spyOn(HTMLMediaElement.prototype, "pause").mockImplementation(() => undefined);
  media.getUserMedia.mockResolvedValue(stream(track()));
  const { call } = await opened(true);
  call.stopTurn();
  await call.toggleCamera();
  voice.sessions[0].onEvent({ kind: "heard", input: "me", text: "See me?" });
  await vi.waitFor(() => expect(agents.agentCallTurn).toHaveBeenCalled());
  expect(agents.turns[1].options.frames).toEqual([]);
});
