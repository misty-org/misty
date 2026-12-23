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
    remoteParticipants = new Map<string, Participant>();
    localParticipant = new LocalParticipant("me");
    connectError: unknown = null;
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
    Disconnected: "disconnected",
  },
  Track: { Source: lk.Source, Kind: lk.Kind },
  ConnectionQuality: { Excellent: "excellent", Good: "good", Poor: "poor", Lost: "lost" },
  VideoQuality: { LOW: 0, MEDIUM: 1, HIGH: 2 },
  DisconnectReason: { ROOM_DELETED: 5, PARTICIPANT_REMOVED: 4, CLIENT_INITIATED: 1 },
  createAudioAnalyser: () => ({ calculateVolume: () => lk.volume, cleanup: vi.fn() }),
}));

const signals = vi.hoisted(() => ({
  made: [] as Array<{
    events: { changed(): void; lowered(): void; muted(): void };
    mayModerate?: (identity: string) => boolean;
    tellMuted: ReturnType<typeof vi.fn>;
    lowerHandOf: ReturnType<typeof vi.fn>;
    react: ReturnType<typeof vi.fn>;
    dispose: ReturnType<typeof vi.fn>;
  }>,
}));
vi.mock("@misty/work/calls/call_signals", () => ({
  CallSignals: class {
    view = {
      hands: new Map<string, number>(),
      deaf: new Set<string>(),
      reactions: new Map(),
    };
    tellMuted = vi.fn();
    lowerHandOf = vi.fn();
    dispose = vi.fn();
    react = vi.fn((emoji: string) => {
      this.view.reactions.set(this.me, { emoji, at: 1 });
      this.events.changed();
    });
    me: string;
    constructor(
      room: { localParticipant: { identity: string } },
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
  },
}));

const ui = vi.hoisted(() => ({ notify: vi.fn() }));
vi.mock("@misty/ui", () => ui);

const api = vi.hoisted(() => ({
  callToken: vi.fn(async () => ({ token: "t", url: "wss://calls", room: "dm:d1" })),
  moderateCall: vi.fn(async () => undefined),
}));
vi.mock("@misty/work/calls/call_api", () => ({ callAPI: api }));

const sounds = vi.hoisted(() => ({ playCallSound: vi.fn() }));
vi.mock("./call_sounds", () => sounds);

const screen = vi.hoisted(() => ({
  shareScreenAudio: vi.fn(async (_room: unknown, _onEnd: () => void) =>
    vi.fn(async () => undefined),
  ),
}));
vi.mock("./screen_audio_port", () => ({
  screenAudioPort: { maybe: () => screen.shareScreenAudio },
}));

const noise = vi.hoisted(() => ({
  applyNoiseReduction: vi.fn(async () => undefined),
  suspendNoiseReductionContext: vi.fn(),
}));
vi.mock("./noise_reduction", () => noise);

const moderators = vi.hoisted(() => ({
  moderatesVoice: vi.fn(() => true),
  prepareVoiceModerators: vi.fn(),
}));
vi.mock("@/features/spaces", () => ({
  memberCan: moderators.moderatesVoice,
  prepareMemberCan: async (spaceId: string) => moderators.prepareVoiceModerators(spaceId),
  onRealtimeMessage: vi.fn(),
  onRealtimeOpen: vi.fn(),
  sendRealtimeMessage: vi.fn(),
  spaceRequest: vi.fn(),
  useVoicePresence: { getState: () => ({ bySpace: {} }), subscribe: vi.fn() },
}));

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
    canPickSpeaker: () => devices.speakerPickable,
  };
});

vi.mock("@misty/work/calls/call_room", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  checkCallRoom: vi.fn(),
}));

import "./call_home";
import { useCallStore, type ActiveCall } from "@misty/work/calls/call_store";
import { savedCallDevice, useSavedCallAudio, useSavedNoiseReduction } from "./call_devices";
import { AGENT_VOICE_PREFIX, useLiveKitCall } from "@misty/work/calls/use_live_kit_call";

type FakeRoom = InstanceType<typeof lk.Room>;

function makeCall(extra: Partial<ActiveCall> = {}): ActiveCall {
  return {
    place: { kind: "voice", spaceId: "sp1", channelId: "d1", name: "Call" },
    room: "dm:d1",
    video: false,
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
  lk.rooms.length = 0;
  lk.waiting = [];
  lk.configure = undefined;
  lk.volume = 0.5;
  signals.made.length = 0;
  devices.speakerPickable = true;
  useSavedCallAudio.setState({ value: { muted: false, deafened: false } });
  useSavedNoiseReduction.setState({ value: true });
  useCallStore.setState({ active: null, speaking: [], mic: null, audio: null });
});

afterEach(() => {
  vi.useRealTimers();
  vi.clearAllMocks();
});

describe("joining", () => {
  it("connects, goes live, plays the join sound and turns the microphone on", async () => {
    lk.waiting = [person("ana")];
    const { result, room } = await joined();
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
      room.localParticipant.micFails = new Error("busy");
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

  it("says why a call never connected, though LiveKit first reports it as disconnected", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    lk.configure = (room) => {
      room.connect = vi.fn(async () => {
        room.emit("disconnected");
        throw new lk.ConnectionError("lost");
      });
    };
    useCallStore.setState({ active: makeCall() });
    const { unmount } = renderHook(() => useLiveKitCall(makeCall(), 4));
    // The app stops drawing the call as soon as it has ended.
    const stop = useCallStore.subscribe((state) => {
      if (!state.active) unmount();
    });
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "The call couldn’t connect.",
        tone: "error",
      }),
    );
    stop();
  });

  it("says when this month's call time is used up", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    api.callToken.mockRejectedValueOnce(
      Object.assign(new Error("call limit reached"), { code: "call_limit_reached" }),
    );
    useCallStore.setState({ active: makeCall() });
    renderHook(() => useLiveKitCall(makeCall(), 4));
    await waitFor(() =>
      expect(ui.notify).toHaveBeenCalledWith({
        message: "You’ve used this month’s call time.",
        tone: "error",
      }),
    );
  });

  it("on leaving plays the leave sound and disconnects", async () => {
    const { unmount, room } = await joined();
    unmount();
    await flush();
    expect(sounds.playCallSound).toHaveBeenCalledWith("leave");
    expect(room.disconnect).toHaveBeenCalled();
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

  it("hears a person's microphone and an agent's voice", async () => {
    const ana = person("ana");
    const mic = ana.publish(new lk.Publication(lk.Source.Microphone, lk.Kind.Audio, { a: 1 }));
    const voice = ana.publish(
      new lk.Publication(lk.Source.Unknown, lk.Kind.Audio, { v: 1 }, `${AGENT_VOICE_PREFIX}scout`),
    );
    lk.waiting = [ana];
    const { result } = await joined();
    const heard = result.current.people.find((p) => p.id === "ana")?.audio;
    expect(heard).toEqual([mic.track, voice.track]);
    expect(mic.setSubscribed).toHaveBeenCalledWith(true);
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
    ];
    for (const [why, message] of reasons) {
      const { room, unmount } = await joined();
      if (why) room.localParticipant.attributes["misty.removed"] = why;
      act(() => room.emit("disconnected", 4));
      expect(ui.notify).toHaveBeenCalledWith({ message });
      unmount();
    }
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
    expect(moderators.moderatesVoice).toHaveBeenCalledWith("sp1", "ana", "members.remove");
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
    await waitFor(() => expect(noise.applyNoiseReduction).toHaveBeenCalledWith(track, true));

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
    expect(room.localParticipant.setScreenShareEnabled).toHaveBeenCalledWith(
      true,
      expect.objectContaining({ audio: false }),
    );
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
