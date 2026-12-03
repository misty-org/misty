import { act, renderHook, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const lk = vi.hoisted(() => {
  type Handler = (...args: unknown[]) => void;
  class Emitter {
    handlers = new Map<string, Set<Handler>>();
    on(event: string, handler: Handler) {
      if (!this.handlers.has(event)) this.handlers.set(event, new Set());
      this.handlers.get(event)!.add(handler);
      return this;
    }
    off(event: string, handler: Handler) {
      this.handlers.get(event)?.delete(handler);
      return this;
    }
    emit(event: string, ...args: unknown[]) {
      for (const handler of [...(this.handlers.get(event) ?? [])]) handler(...args);
    }
  }
  const Source = {
    Camera: "camera",
    Microphone: "microphone",
    ScreenShare: "screen_share",
    ScreenShareAudio: "screen_share_audio",
    Unknown: "unknown",
  };
  const Kind = { Audio: "audio", Video: "video" };
  class LocalAudioTrack {
    mediaStreamTrack = { id: "mic-media" };
    restartTrack = vi.fn(async () => undefined);
  }
  class Publication {
    setSubscribed = vi.fn();
    setVideoQuality = vi.fn();
    isMuted = false;
    isEncrypted = true;
    constructor(
      public source: string,
      public kind: string,
      public track: unknown,
      public trackName = source,
    ) {}
  }
  class Participant {
    isSpeaking = false;
    isMicrophoneEnabled = false;
    isCameraEnabled = false;
    isScreenShareEnabled = false;
    connectionQuality = "excellent";
    trackPublications = new Map<string, Publication>();
    attributes: Record<string, string> = {};
    setVolume = vi.fn();
    constructor(public identity: string) {}
    getTrackPublication(source: string) {
      return [...this.trackPublications.values()].find((p) => p.source === source);
    }
    publish(publication: Publication) {
      this.trackPublications.set(publication.trackName, publication);
      return publication;
    }
  }
  class LocalParticipant extends Participant {
    micFails: unknown = null;
    setMicrophoneEnabled = vi.fn(async (on: boolean) => {
      if (this.micFails) throw this.micFails;
      this.isMicrophoneEnabled = on;
      if (on) this.publish(new Publication(Source.Microphone, Kind.Audio, new LocalAudioTrack()));
      else this.trackPublications.delete(Source.Microphone);
    });
    setCameraEnabled = vi.fn(async (on: boolean) => {
      this.isCameraEnabled = on;
    });
    setScreenShareEnabled = vi.fn(async (on: boolean) => {
      this.isScreenShareEnabled = on;
    });
  }
  const rooms: Room[] = [];
  class Room extends Emitter {
    isE2EEEnabled = false;
    autoE2EE = true;
    remoteParticipants = new Map<string, Participant>();
    localParticipant = new LocalParticipant("me");
    connectError: unknown = null;
    setE2EEEnabled = vi.fn(async (on: boolean) => {
      if (this.autoE2EE) this.isE2EEEnabled = on;
    });
    connect = vi.fn(async () => {
      if (this.connectError) throw this.connectError;
      for (const person of lk.waiting) this.remoteParticipants.set(person.identity, person);
    });
    disconnect = vi.fn(async () => undefined);
    getActiveDevice = vi.fn(() => "");
    switchActiveDevice = vi.fn(async () => true);
    constructor(public options: unknown) {
      super();
      rooms.push(this);
      lk.configure?.(this);
    }
  }
  class ConnectionError extends Error {}
  return {
    Emitter,
    Room,
    Participant,
    LocalAudioTrack,
    Publication,
    ConnectionError,
    rooms,
    Source,
    Kind,
    waiting: [] as Participant[],
    configure: undefined as undefined | ((room: Room) => void),
    supported: true,
    volume: 0.5,
  };
});

vi.mock("livekit-client", () => ({
  Room: lk.Room,
  LocalAudioTrack: lk.LocalAudioTrack,
  ConnectionError: lk.ConnectionError,
  RoomEvent: {
    ParticipantConnected: "participantConnected",
    ParticipantDisconnected: "participantDisconnected",
    TrackPublished: "trackPublished",
    TrackUnpublished: "trackUnpublished",
    TrackSubscribed: "trackSubscribed",
    TrackUnsubscribed: "trackUnsubscribed",
    TrackMuted: "trackMuted",
    TrackUnmuted: "trackUnmuted",
    LocalTrackPublished: "localTrackPublished",
    LocalTrackUnpublished: "localTrackUnpublished",
    ActiveSpeakersChanged: "activeSpeakersChanged",
    ConnectionQualityChanged: "connectionQualityChanged",
    Reconnecting: "reconnecting",
    Reconnected: "reconnected",
    EncryptionError: "encryptionError",
    Disconnected: "disconnected",
    ParticipantEncryptionStatusChanged: "participantEncryptionStatusChanged",
  },
  Track: { Source: lk.Source, Kind: lk.Kind },
  ConnectionQuality: { Excellent: "excellent", Good: "good", Poor: "poor", Lost: "lost" },
  VideoQuality: { LOW: 0, MEDIUM: 1, HIGH: 2 },
  DisconnectReason: { ROOM_DELETED: 5, PARTICIPANT_REMOVED: 4, CLIENT_INITIATED: 1 },
  isE2EESupported: () => lk.supported,
  createAudioAnalyser: () => ({ calculateVolume: () => lk.volume, cleanup: vi.fn() }),
}));

const rotation = vi.hoisted(() => ({
  hooks: null as null | { keyed(): void; base(next: Uint8Array): void },
  keys: {
    keyed: true,
    ready: Promise.resolve(),
    stop: vi.fn(),
    ask: vi.fn(),
    refresh: vi.fn(),
    check: vi.fn(),
  },
}));
vi.mock("./key_rotation", () => ({
  CallKeyProvider: class {
    remember = vi.fn(async () => undefined);
    use = vi.fn();
  },
  startKeyRotation: vi.fn(async (_room: unknown, _provider: unknown, _key: unknown, hooks) => {
    rotation.hooks = hooks;
    return rotation.keys;
  }),
}));

const signals = vi.hoisted(() => ({
  made: [] as Array<{
    events: { changed(): void; lowered(): void; muted(): void };
    mayModerate?: (identity: string) => boolean;
    setKey: ReturnType<typeof vi.fn>;
    tellMuted: ReturnType<typeof vi.fn>;
    lowerHandOf: ReturnType<typeof vi.fn>;
    react: ReturnType<typeof vi.fn>;
    say: ReturnType<typeof vi.fn>;
    dispose: ReturnType<typeof vi.fn>;
  }>,
}));
vi.mock("./call_signals", () => ({
  CallSignals: class {
    view = {
      hands: new Map<string, number>(),
      deaf: new Set<string>(),
      reactions: new Map(),
      captionsWanted: new Set<string>(),
      captions: [] as unknown[],
    };
    setKey = vi.fn();
    tellMuted = vi.fn();
    lowerHandOf = vi.fn();
    say = vi.fn();
    dispose = vi.fn();
    react = vi.fn((emoji: string) => {
      this.view.reactions.set(this.me, { emoji, at: 1 });
      this.events.changed();
    });
    me: string;
    constructor(
      room: { localParticipant: { identity: string } },
      _key: unknown,
      public events: { changed(): void; lowered(): void; muted(): void },
      public mayModerate?: (identity: string) => boolean,
    ) {
      this.me = room.localParticipant.identity;
      signals.made.push(this as never);
    }
    current = () => this.view;
    setHand(up: boolean) {
      if (up) this.view.hands.set(this.me, 1);
      else this.view.hands.delete(this.me);
      this.events.changed();
    }
    setDeaf(on: boolean) {
      if (on) this.view.deaf.add(this.me);
      else this.view.deaf.delete(this.me);
      this.events.changed();
    }
    setCaptions(on: boolean) {
      if (on) this.view.captionsWanted.add(this.me);
      else this.view.captionsWanted.delete(this.me);
      this.events.changed();
    }
  },
}));

const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", () => ui);

const api = vi.hoisted(() => ({
  callToken: vi.fn(async () => ({ token: "t", url: "wss://calls", room: "dm:d1" })),
  moderateCall: vi.fn(async () => undefined),
  ringDm: vi.fn(async () => undefined),
}));
vi.mock("@/features/direct/api", () => ({ directAPI: api }));

const sounds = vi.hoisted(() => ({ playCallSound: vi.fn() }));
vi.mock("./call_sounds", () => sounds);

const screen = vi.hoisted(() => ({
  shareScreenAudio: vi.fn(async (_room: unknown, _onEnd: () => void) =>
    vi.fn(async () => undefined),
  ),
}));
vi.mock("./screen_audio", () => screen);

const noise = vi.hoisted(() => ({ applyNoiseReduction: vi.fn(async () => undefined) }));
vi.mock("./noise_reduction", () => noise);

const captions = vi.hoisted(() => ({
  captionVoice: vi.fn((_track: unknown, _say: (text: string) => void) => vi.fn()),
}));
vi.mock("./call_captions", () => captions);

const moderators = vi.hoisted(() => ({
  moderatesVoice: vi.fn(() => true),
  prepareVoiceModerators: vi.fn(),
}));
vi.mock("./call_moderators", () => moderators);

const devices = vi.hoisted(() => ({ speakerPickable: true }));
vi.mock("./call_devices", async () => {
  const { create } = await import("zustand");
  const setting = <T>(value: T) =>
    create<{ value: T; set(next: T | ((current: T) => T)): void }>((set, get) => ({
      value,
      set: (next) =>
        set({
          value:
            typeof next === "function" ? (next as (current: T) => T)(get().value) : (next as T),
        }),
    }));
  return {
    useSavedCallAudio: setting({ muted: false, deafened: false }),
    useSavedNoiseReduction: setting(true),
    savedCallDevice: {
      audioinput: setting("mic-1"),
      audiooutput: setting(""),
      videoinput: setting(""),
    },
    rememberSpeaker: vi.fn(async () => undefined),
    canPickSpeaker: () => devices.speakerPickable,
    microphoneFailure: (_error: unknown, fallback: string) => fallback,
  };
});

vi.mock("./call_keys", () => ({
  newCallKey: () => new Uint8Array(32),
  openRingKey: vi.fn(),
  sealForDm: vi.fn(),
}));
vi.mock("./call_room", () => ({ checkCallRoom: vi.fn() }));
vi.mock("./call_support", () => ({ callEncryptionSupported: () => true }));
vi.mock("@/features/direct/direct_data", () => ({ peekDm: () => undefined }));

import { useCallStore, type ActiveCall } from "./call_store";
import { savedCallDevice, useSavedCallAudio, useSavedNoiseReduction } from "./call_devices";
import { AGENT_VOICE_PREFIX, useLiveKitCall } from "./use_live_kit_call";

type FakeRoom = InstanceType<typeof lk.Room>;

class FakeWorker {
  terminate = vi.fn();
}

const RealURL = URL;
class LenientURL extends RealURL {
  constructor(url: string | URL, base?: string | URL) {
    try {
      super(url, base);
    } catch {
      super(String(url), "file:///");
    }
  }
}

const key = new Uint8Array(32) as Uint8Array<ArrayBuffer>;

function makeCall(extra: Partial<ActiveCall> = {}): ActiveCall {
  return {
    place: { kind: "dm", dmId: "d1" },
    room: "dm:d1",
    video: false,
    key,
    state: "connecting",
    caller: true,
    answered: false,
    ...extra,
  };
}

function person(identity: string) {
  return new lk.Participant(identity);
}

async function joined(extra: Partial<ActiveCall> = {}, maxPeople = 8) {
  const call = makeCall(extra);
  useCallStore.setState({ active: call });
  const hook = renderHook(({ c }) => useLiveKitCall(c, maxPeople), {
    initialProps: { c: call },
  });
  await waitFor(() => expect(useCallStore.getState().active?.state).toBe("live"));
  const room = lk.rooms.at(-1) as FakeRoom;
  return { ...hook, room };
}

const flush = () => act(async () => {});

beforeEach(() => {
  vi.stubGlobal("Worker", FakeWorker);
  vi.stubGlobal("URL", LenientURL);
  lk.rooms.length = 0;
  lk.waiting = [];
  lk.configure = undefined;
  lk.supported = true;
  lk.volume = 0.5;
  signals.made.length = 0;
  rotation.keys.keyed = true;
  rotation.keys.ready = Promise.resolve();
  devices.speakerPickable = true;
  useSavedCallAudio.setState({ value: { muted: false, deafened: false } });
  useSavedNoiseReduction.setState({ value: true });
  useCallStore.setState({ active: null, incoming: null, speaking: [], mic: null, audio: null });
});

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  vi.clearAllMocks();
});

describe("joining", () => {
  it("connects encrypted, goes live, plays the join sound and turns the microphone on", async () => {
    lk.waiting = [person("ana")];
    const { result, room } = await joined();
    expect(room.setE2EEEnabled).toHaveBeenCalledWith(true);
    expect(api.callToken).toHaveBeenCalledWith("dm:d1");
    expect(room.connect).toHaveBeenCalledWith("wss://calls", "t", { autoSubscribe: false });
    expect(useCallStore.getState().active?.answered).toBe(true);
    expect(sounds.playCallSound).toHaveBeenCalledWith("join");
    await waitFor(() => expect(result.current.micOn).toBe(true));
    expect(result.current.people.map((p) => [p.id, p.self])).toEqual([
      ["me", true],
      ["ana", false],
    ]);
    expect(useCallStore.getState().mic?.on).toBe(true);
    expect(useCallStore.getState().audio?.micOn).toBe(true);
  });

  it("joins muted when asked to, and deafened when that was remembered", async () => {
    useSavedCallAudio.setState({ value: { muted: false, deafened: true } });
    const { result, room } = await joined({ muted: true });
    await flush();
    expect(room.localParticipant.setMicrophoneEnabled).not.toHaveBeenCalled();
    expect(result.current.micOn).toBe(false);
    expect(result.current.deafened).toBe(true);
  });

  it("turns the camera on for a video call and says so when it can't", async () => {
    lk.configure = (room) => {
      room.localParticipant.setCameraEnabled.mockRejectedValueOnce(new Error("busy"));
    };
    await joined({ video: true });
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith(
        expect.objectContaining({
          message: "Your camera couldn’t be turned on, so you joined with sound only.",
        }),
      ),
    );
  });

  it("says the microphone couldn't start and joins muted", async () => {
    lk.configure = (room) => {
      room.localParticipant.micFails = Object.assign(new Error("denied"), {
        name: "NotAllowedError",
      });
    };
    const { result } = await joined();
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "Your microphone couldn’t be turned on, so you joined muted.",
        tone: "error",
      }),
    );
    expect(result.current.micOn).toBe(false);
  });

  it("leaves at once where encryption isn't supported", async () => {
    lk.supported = false;
    useCallStore.setState({ active: makeCall() });
    renderHook(() => useLiveKitCall(makeCall(), 4));
    expect(useCallStore.getState().active).toBeNull();
    expect(lk.rooms).toHaveLength(0);
  });

  it("ends a call that holds more people than allowed", async () => {
    lk.waiting = [person("ana"), person("ben")];
    useCallStore.setState({ active: makeCall() });
    renderHook(() => useLiveKitCall(makeCall(), 2));
    await waitFor(() => expect(useCallStore.getState().active).toBeNull());
    expect(ui.notify).toHaveBeenCalledWith({
      message: "A call holds at most 2 people.",
      tone: "error",
    });
  });

  it("waits for encryption to start and ends the call if it never does", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    lk.configure = (room) => {
      room.autoE2EE = false;
    };
    useCallStore.setState({ active: makeCall() });
    renderHook(() => useLiveKitCall(makeCall(), 4));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10_000);
    });
    expect(useCallStore.getState().active).toBeNull();
    expect(ui.notify).toHaveBeenCalledWith({
      message: "The call couldn’t be encrypted, so it ended.",
      tone: "error",
    });
  });

  it("goes on once this person's encryption reports itself on", async () => {
    lk.configure = (room) => {
      room.autoE2EE = false;
    };
    useCallStore.setState({ active: makeCall() });
    renderHook(() => useLiveKitCall(makeCall(), 4));
    await waitFor(() => expect(lk.rooms.at(-1)?.connect).toHaveBeenCalled());
    const room = lk.rooms.at(-1) as FakeRoom;
    await flush();
    act(() => room.emit("participantEncryptionStatusChanged", true, person("ana")));
    expect(useCallStore.getState().active?.state).toBe("connecting");
    act(() => room.emit("participantEncryptionStatusChanged", true, room.localParticipant));
    await waitFor(() => expect(useCallStore.getState().active?.state).toBe("live"));
  });

  it("says a call is full when the server refuses for that", async () => {
    lk.configure = (room) => {
      room.connectError = Object.assign(new Error("nope"), { code: "room_full" });
    };
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    useCallStore.setState({ active: makeCall() });
    renderHook(() => useLiveKitCall(makeCall(), 4));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({ message: "This call is full.", tone: "error" }),
    );
  });

  it("asks again after a connection error to tell a full call from a failed one", async () => {
    lk.configure = (room) => {
      room.connectError = new lk.ConnectionError("lost");
    };
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    api.callToken
      .mockResolvedValueOnce({ token: "t", url: "u", room: "r" })
      .mockRejectedValueOnce(new Error("max participants reached"));
    useCallStore.setState({ active: makeCall() });
    renderHook(() => useLiveKitCall(makeCall(), 4));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({ message: "This call is full.", tone: "error" }),
    );

    useCallStore.setState({ active: makeCall() });
    renderHook(() => useLiveKitCall(makeCall({ room: "dm:d2" }), 4));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "The call couldn’t connect.",
        tone: "error",
      }),
    );
  });

  it("on leaving plays the leave sound, stops the keys and disconnects", async () => {
    const { unmount, room } = await joined();
    unmount();
    await flush();
    expect(sounds.playCallSound).toHaveBeenCalledWith("leave");
    expect(rotation.keys.stop).toHaveBeenCalled();
    expect(room.disconnect).toHaveBeenCalled();
  });

  it("tells each person's key change to the signals", async () => {
    await joined();
    const next = new Uint8Array(32).fill(7);
    act(() => rotation.hooks?.base(next));
    expect(signals.made.at(-1)?.setKey).toHaveBeenCalledWith(next);
  });
});

describe("people coming and going", () => {
  it("plays sounds, subscribes to what they publish and drops their screen when it ends", async () => {
    const { result, room } = await joined();
    const ana = person("ana");
    const mic = ana.publish(new lk.Publication(lk.Source.Microphone, lk.Kind.Audio, { a: 1 }));
    const shared = ana.publish(
      new lk.Publication(lk.Source.ScreenShare, lk.Kind.Video, { attach: vi.fn() }),
    );
    room.remoteParticipants.set("ana", ana);
    act(() => room.emit("participantConnected", ana));
    expect(sounds.playCallSound).toHaveBeenCalledWith("personJoined");

    act(() => room.emit("trackPublished", mic, ana));
    expect(mic.setSubscribed).toHaveBeenCalledWith(true);
    act(() => room.emit("trackPublished", shared, ana));
    expect(shared.setSubscribed).toHaveBeenCalledWith(false);

    act(() => result.current.watch("ana", true));
    expect(shared.setSubscribed).toHaveBeenLastCalledWith(true);
    expect(result.current.people.find((p) => p.id === "ana")?.watching).toBe(true);
    expect(result.current.people.find((p) => p.id === "ana")?.sharing).toBe(true);

    act(() => room.emit("trackUnpublished", shared, ana));
    expect(result.current.people.find((p) => p.id === "ana")?.watching).toBe(false);

    room.remoteParticipants.delete("ana");
    act(() => room.emit("participantDisconnected", ana));
    expect(sounds.playCallSound).toHaveBeenCalledWith("personLeft");
    expect(result.current.people.map((p) => p.id)).toEqual(["me"]);
  });

  it("hears only encrypted sound, including an agent's voice", async () => {
    const ana = person("ana");
    const plain = ana.publish(new lk.Publication(lk.Source.Microphone, lk.Kind.Audio, { a: 1 }));
    plain.isEncrypted = false;
    const voice = ana.publish(
      new lk.Publication(lk.Source.Unknown, lk.Kind.Audio, { v: 1 }, `${AGENT_VOICE_PREFIX}scout`),
    );
    lk.waiting = [ana];
    const { result } = await joined();
    const heard = result.current.people.find((p) => p.id === "ana")?.audio;
    expect(heard).toEqual([voice.track]);
  });

  it("warns someone left alone that the call will end", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    useCallStore.setState({ active: makeCall() });
    renderHook(() => useLiveKitCall(makeCall(), 4));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(useCallStore.getState().active?.state).toBe("live");
    await act(async () => {
      await vi.advanceTimersByTimeAsync(4 * 60_000);
    });
    expect(ui.notify).toHaveBeenCalledWith({
      message: "You’re the only one here. The call ends in a minute.",
    });
  });

  it("names who is speaking in the call's store", async () => {
    const { room } = await joined();
    act(() => room.emit("activeSpeakersChanged", [person("ben"), person("ana")]));
    expect(useCallStore.getState().speaking).toEqual(["ana", "ben"]);
  });

  it("sets each person's own volume", async () => {
    const ana = person("ana");
    lk.waiting = [ana];
    const { result } = await joined();
    act(() => result.current.setVolume("ana", 0.3));
    expect(ana.setVolume).toHaveBeenCalledWith(0.3);
    expect(result.current.people.find((p) => p.id === "ana")?.volume).toBe(0.3);
    act(() => result.current.setVolume("nobody", 0.3));
  });
});

describe("connection", () => {
  it("shows reconnecting only after a grace period, and catches up once back", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const ana = person("ana");
    const mic = ana.publish(new lk.Publication(lk.Source.Microphone, lk.Kind.Audio, {}));
    lk.waiting = [ana];
    useCallStore.setState({ active: makeCall() });
    const { result } = renderHook(() => useLiveKitCall(makeCall(), 4));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    const room = lk.rooms.at(-1) as FakeRoom;
    act(() => room.emit("reconnecting"));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3000);
    });
    expect(result.current.reconnecting).toBe(false);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1000);
    });
    expect(result.current.reconnecting).toBe(true);
    mic.setSubscribed.mockClear();
    act(() => room.emit("reconnected"));
    expect(result.current.reconnecting).toBe(false);
    expect(mic.setSubscribed).toHaveBeenCalledWith(true);
  });

  it("lowers incoming video on a poor connection and raises it again once it holds", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    const ana = person("ana");
    const camera = ana.publish(new lk.Publication(lk.Source.Camera, lk.Kind.Video, {}));
    lk.waiting = [ana];
    useCallStore.setState({ active: makeCall() });
    const { result } = renderHook(() => useLiveKitCall(makeCall(), 4));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    const room = lk.rooms.at(-1) as FakeRoom;
    ana.connectionQuality = "poor";
    act(() => room.emit("connectionQualityChanged", "poor", ana));
    expect(camera.setVideoQuality).not.toHaveBeenCalled();
    expect(result.current.people.find((p) => p.id === "ana")?.weak).toBe(true);

    act(() => room.emit("connectionQualityChanged", "lost", room.localParticipant));
    expect(camera.setVideoQuality).toHaveBeenCalledWith(0);
    const later = new lk.Publication(lk.Source.Camera, lk.Kind.Video, {});
    act(() => room.emit("trackPublished", later, ana));
    expect(later.setVideoQuality).toHaveBeenCalledWith(0);

    act(() => room.emit("connectionQualityChanged", "good", room.localParticipant));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(10_000);
    });
    expect(camera.setVideoQuality).toHaveBeenLastCalledWith(2);
  });

  it("says why the call ended when the server closes it", async () => {
    const { room } = await joined();
    act(() => room.emit("disconnected", 5));
    expect(ui.notify).toHaveBeenCalledWith({
      message: "The call ended because no one else was in it.",
    });
    expect(useCallStore.getState().active).toBeNull();
  });

  it("says when a moderator, or the Space, removed this person", async () => {
    const reasons: Array<[string | undefined, string]> = [
      [undefined, "A moderator removed you from the call."],
      ["space", "You’re no longer in this Space’s call."],
      ["direct", "The call ended."],
    ];
    for (const [why, message] of reasons) {
      const { room, unmount } = await joined();
      if (why) room.localParticipant.attributes["misty.removed"] = why;
      act(() => room.emit("disconnected", 4));
      expect(ui.notify).toHaveBeenCalledWith({ message });
      unmount();
    }
  });

  it("asks for keys again when frames can't be decrypted, and warns after repeated failures", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "Date"] });
    const ana = person("ana");
    lk.waiting = [ana];
    useCallStore.setState({ active: makeCall() });
    renderHook(() => useLiveKitCall(makeCall(), 4));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    const room = lk.rooms.at(-1) as FakeRoom;
    const missing = Object.assign(new Error("MissingKey for participant ana"), {});
    act(() => room.emit("encryptionError", missing));
    expect(rotation.keys.ask).toHaveBeenCalledTimes(1);
    expect(rotation.keys.refresh).toHaveBeenCalledWith("ana");
    expect(rotation.keys.check).toHaveBeenCalledWith("ana");

    act(() => room.emit("encryptionError", missing));
    expect(rotation.keys.ask).toHaveBeenCalledTimes(1);

    for (let i = 0; i < 2; i++) {
      vi.setSystemTime(Date.now() + 5000);
      act(() =>
        room.emit("encryptionError", new Error("InvalidKey key set not found for zed at index 2")),
      );
    }
    expect(rotation.keys.refresh).toHaveBeenLastCalledWith(undefined);
    expect(ui.notify).toHaveBeenCalledWith({
      message: "Someone in the call can’t be heard or seen on this computer.",
      tone: "error",
    });

    const other = vi.spyOn(console, "error").mockImplementation(() => undefined);
    act(() => room.emit("encryptionError", new Error("worker crashed")));
    expect(other).toHaveBeenCalled();
  });
});

describe("controls", () => {
  it("mutes and unmutes the microphone, remembering it and playing sounds", async () => {
    const { result, room } = await joined();
    await waitFor(() => expect(result.current.micOn).toBe(true));
    act(() => result.current.toggleMic());
    await waitFor(() => expect(result.current.micOn).toBe(false));
    expect(useSavedCallAudio.getState().value.muted).toBe(true);
    expect(sounds.playCallSound).toHaveBeenCalledWith("mute");

    act(() => useCallStore.getState().mic?.set(true));
    await waitFor(() => expect(result.current.micOn).toBe(true));
    expect(sounds.playCallSound).toHaveBeenCalledWith("unmute");

    room.localParticipant.micFails = new Error("gone");
    act(() => useCallStore.getState().audio?.toggleMic());
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "The microphone couldn’t be turned on.",
        tone: "error",
      }),
    );
  });

  it("deafens, remembering it, and turns the camera on and off", async () => {
    const { result, room } = await joined();
    act(() => result.current.toggleDeafen());
    expect(result.current.deafened).toBe(true);
    expect(useSavedCallAudio.getState().value.deafened).toBe(true);
    act(() => useCallStore.getState().audio?.toggleDeafen());
    expect(result.current.deafened).toBe(false);

    act(() => result.current.toggleCamera());
    await waitFor(() => expect(result.current.cameraOn).toBe(true));
    room.localParticipant.setCameraEnabled.mockRejectedValueOnce(new Error("in use"));
    act(() => result.current.toggleCamera());
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "The camera couldn’t be turned on.",
        tone: "error",
      }),
    );
  });

  it("raises and lowers a hand, offering to lower it after speaking a while", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout"] });
    useCallStore.setState({ active: makeCall() });
    const { result } = renderHook(() => useLiveKitCall(makeCall(), 4));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    const room = lk.rooms.at(-1) as FakeRoom;
    act(() => result.current.toggleHand());
    expect(result.current.handUp).toBe(true);
    room.localParticipant.isSpeaking = true;
    act(() => room.emit("activeSpeakersChanged", [room.localParticipant]));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(3000);
    });
    expect(result.current.offerLowerHand).toBe(true);
    act(() => result.current.toggleHand());
    expect(result.current.offerLowerHand).toBe(false);
  });

  it("captions this person's voice while anyone wants captions", async () => {
    const { result } = await joined();
    await waitFor(() => expect(result.current.micOn).toBe(true));
    act(() => result.current.toggleCaptions());
    expect(result.current.captionsOn).toBe(true);
    expect(captions.captionVoice).toHaveBeenCalledWith({ id: "mic-media" }, expect.any(Function));
    const say = captions.captionVoice.mock.calls[0][1];
    say("hello");
    expect(signals.made.at(-1)?.say).toHaveBeenCalledWith("hello");
  });

  it("notices a microphone that stays silent", async () => {
    vi.useFakeTimers({ toFake: ["setTimeout", "clearTimeout", "setInterval", "clearInterval"] });
    lk.volume = 0;
    useCallStore.setState({ active: makeCall() });
    const { result } = renderHook(() => useLiveKitCall(makeCall(), 4));
    await act(async () => {
      await vi.advanceTimersByTimeAsync(0);
    });
    expect(result.current.micOn).toBe(true);
    await act(async () => {
      await vi.advanceTimersByTimeAsync(6000);
    });
    expect(result.current.silentMic).toBe(true);
  });

  it("reacts and lowers someone's hand through the signals", async () => {
    const { result } = await joined();
    act(() => result.current.react("👍"));
    expect(result.current.people[0].reaction).toEqual({ emoji: "👍", at: 1 });
    act(() => result.current.lowerHandOf("ana"));
    expect(signals.made.at(-1)?.lowerHandOf).toHaveBeenCalledWith("ana");
  });

  it("asks the server to mute or remove someone, telling them when muted", async () => {
    const { result } = await joined();
    act(() => result.current.moderate("ana", "mute"));
    await waitFor(() => expect(signals.made.at(-1)?.tellMuted).toHaveBeenCalledWith("ana"));
    expect(api.moderateCall).toHaveBeenCalledWith("dm:d1", "mute", "ana");

    api.moderateCall.mockRejectedValueOnce(new Error("no"));
    act(() => result.current.moderate("ana", "remove"));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "They couldn’t be removed from the call.",
        tone: "error",
      }),
    );
    api.moderateCall.mockRejectedValueOnce(new Error("no"));
    act(() => result.current.moderate("ana", "mute"));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "They couldn’t be muted.",
        tone: "error",
      }),
    );
  });

  it("takes a moderator's mute and lowered hand with a notice", async () => {
    const { result } = await joined({
      place: { kind: "voice", spaceId: "sp1", channelId: "c1", name: "General" },
      room: "space:sp1:voice:c1",
    });
    expect(moderators.prepareVoiceModerators).toHaveBeenCalledWith("sp1");
    const made = signals.made.at(-1)!;
    expect(made.mayModerate?.("ana")).toBe(true);
    expect(moderators.moderatesVoice).toHaveBeenCalledWith("sp1", "ana");
    act(() => made.events.muted());
    expect(useSavedCallAudio.getState().value.muted).toBe(true);
    expect(ui.notify).toHaveBeenCalledWith({ message: "A moderator muted you." });
    act(() => made.events.lowered());
    expect(ui.notify).toHaveBeenCalledWith({ message: "A moderator lowered your hand." });
    expect(result.current.room).not.toBeNull();
  });

  it("changes noise reduction on the live microphone", async () => {
    const { result, room } = await joined();
    await waitFor(() => expect(result.current.micOn).toBe(true));
    const track = room.localParticipant.getTrackPublication(lk.Source.Microphone)
      ?.track as InstanceType<typeof lk.LocalAudioTrack>;
    act(() => room.emit("localTrackPublished", { source: lk.Source.Microphone, track }));
    expect(noise.applyNoiseReduction).toHaveBeenCalledWith(track, true);

    act(() => result.current.setNoiseReduction(false));
    await waitFor(() => expect(noise.applyNoiseReduction).toHaveBeenLastCalledWith(track, false));
    expect(track.restartTrack).toHaveBeenCalledWith(
      expect.objectContaining({ deviceId: "mic-1", noiseSuppression: false }),
    );
    expect(useSavedNoiseReduction.getState().value).toBe(false);

    noise.applyNoiseReduction.mockRejectedValueOnce(new Error("wasm"));
    act(() => room.emit("localTrackPublished", { source: lk.Source.Microphone, track }));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "Noise reduction couldn’t start.",
        tone: "error",
      }),
    );
  });

  it("switches devices, remembering the choice, and reports a device that fails", async () => {
    const { result, room } = await joined();
    act(() => result.current.pickDevice("audioinput", "mic-2"));
    expect(savedCallDevice.audioinput.getState().value).toBe("mic-2");
    await waitFor(() =>
      expect(room.switchActiveDevice).toHaveBeenCalledWith("audioinput", "mic-2", true),
    );

    act(() => result.current.pickDevice("audiooutput", ""));
    await waitFor(() =>
      expect(room.switchActiveDevice).toHaveBeenCalledWith("audiooutput", "default", false),
    );

    devices.speakerPickable = false;
    room.switchActiveDevice.mockClear();
    act(() => result.current.pickDevice("audiooutput", "spk"));
    expect(room.switchActiveDevice).not.toHaveBeenCalled();

    room.switchActiveDevice.mockRejectedValueOnce(new Error("gone"));
    act(() => useCallStore.getState().audio?.pickDevice("audioinput", "mic-3"));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "That microphone couldn’t be used.",
        tone: "error",
      }),
    );
    room.switchActiveDevice.mockRejectedValueOnce(new Error("gone"));
    act(() => result.current.pickDevice("videoinput", "cam"));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "That camera couldn’t be used.",
        tone: "error",
      }),
    );

    expect(result.current.activeDevice("audioinput")).toBe("mic-3");
    room.getActiveDevice.mockReturnValue("live-mic");
    expect(useCallStore.getState().audio?.activeDevice("audioinput")).toBe("live-mic");
    act(() => useCallStore.getState().audio?.setNoiseReduction(true));
  });

  it("shares the screen with its sound, and stops both", async () => {
    const stop = vi.fn(async () => undefined);
    screen.shareScreenAudio.mockResolvedValueOnce(stop);
    const { result, room } = await joined();
    act(() => result.current.toggleScreen());
    await waitFor(() => expect(result.current.screenOn).toBe(true));
    expect(room.localParticipant.setScreenShareEnabled).toHaveBeenCalledWith(true, {
      audio: false,
    });
    act(() => result.current.toggleScreen());
    await waitFor(() => expect(result.current.screenOn).toBe(false));
    expect(stop).toHaveBeenCalled();
  });

  it("keeps sharing the picture when the screen's sound can't be shared or stops", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    screen.shareScreenAudio.mockRejectedValueOnce(new Error("no tap"));
    const { result, room } = await joined();
    act(() => result.current.toggleScreen());
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "Your screen’s sound couldn’t be shared.",
        tone: "error",
      }),
    );
    expect(result.current.screenOn).toBe(true);

    act(() => result.current.toggleScreen());
    await waitFor(() => expect(result.current.screenOn).toBe(false));
    let ended!: () => void;
    screen.shareScreenAudio.mockImplementationOnce(async (_room: unknown, onEnd: () => void) => {
      ended = onEnd;
      return vi.fn(async () => undefined);
    });
    act(() => result.current.toggleScreen());
    await waitFor(() => expect(result.current.screenOn).toBe(true));
    act(() => ended());
    expect(ui.notify).toHaveBeenCalledWith({
      message: "Your screen’s sound stopped.",
      tone: "error",
    });
    act(() =>
      room.emit("localTrackUnpublished", { source: lk.Source.ScreenShare, track: undefined }),
    );

    room.localParticipant.setScreenShareEnabled.mockRejectedValueOnce(new Error("denied"));
    act(() => result.current.toggleScreen());
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "The screen couldn’t be shared.",
        tone: "error",
      }),
    );
  });

  it("leaves through the call's store", async () => {
    const { result } = await joined();
    act(() => result.current.leave());
    expect(useCallStore.getState().active).toBeNull();
  });
});
