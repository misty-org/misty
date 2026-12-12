import { useCallback, useEffect, useRef, useState } from "react";
import {
  ConnectionError,
  ConnectionQuality,
  LocalAudioTrack,
  createAudioAnalyser,
  DisconnectReason,
  Room,
  RoomEvent,
  Track,
  VideoQuality,
  isE2EESupported,
  type LocalTrackPublication,
  type Participant,
  type RemoteParticipant,
  type RemoteTrackPublication,
  type ScreenShareCaptureOptions,
} from "livekit-client";
import { notify } from "@misty/ui";
import { callAPI } from "./call_api";
import { callLimitReached } from "./call_room";
import { useCallStore, type ActiveCall } from "./call_store";
import { playCallSound } from "./call_sounds";
import { CallKeyProvider, startKeyRotation, type KeyRotation } from "./key_rotation";
import { shareScreenAudio } from "./screen_audio";
import {
  canPickSpeaker,
  rememberSpeaker,
  useSavedCallAudio,
  savedCallDevice,
  useSavedNoiseReduction,
  microphoneFailure,
  type CallDeviceKind,
} from "./call_devices";
import { CallSignals, type CallReaction, type SignalsView } from "./call_signals";
import { applyNoiseReduction, suspendNoiseReductionContext } from "./noise_reduction";
import { moderatesVoice, prepareVoiceModerators } from "./call_moderators";

export interface CallVideo {
  attach(element: HTMLMediaElement): unknown;
  detach(element: HTMLMediaElement): unknown;
}

export interface CallPerson {
  id: string;
  name: string;
  self: boolean;
  speaking: boolean;
  micOn: boolean;
  camera?: CallVideo;
  screen?: CallVideo;
  sharing: boolean;
  watching: boolean;
  weak: boolean;
  hand: boolean;
  handPlace?: number;
  deafened: boolean;
  reaction?: CallReaction;
  volume: number;
  audio: Track[];
}

export interface ScreenSharePreset {
  resolution?: "720p" | "1080p" | "1440p";
  fps?: 15 | 30 | 60;
  contentHint?: "detail" | "motion";
  audio?: boolean;
}

export interface CallControls {
  room: Room | null;
  people: CallPerson[];
  baseKey: Uint8Array<ArrayBuffer>;
  micOn: boolean;
  cameraOn: boolean;
  screenOn: boolean;
  reconnecting: boolean;
  audioBlocked?: boolean;
  deafened: boolean;
  handUp: boolean;
  noiseReduction: boolean;
  silentMic: boolean;
  systemMic?: boolean;
  offerLowerHand: boolean;
  startAudio?(): void;
  toggleDeafen(): void;
  toggleHand(): void;
  lowerHandOf(personId: string): void;
  moderate(personId: string, action: "mute" | "remove"): void;
  react(emoji: string): void;
  setNoiseReduction(on: boolean): void;
  setVolume(personId: string, volume: number): void;
  activeDevice(kind: CallDeviceKind): string;
  pickDevice(kind: CallDeviceKind, deviceId: string): void;
  toggleMic(): void;
  toggleCamera(): void;
  toggleScreen(preset?: ScreenSharePreset): void;
  watch(personId: string, on: boolean): void;
  leave(): void;
}

const screenSources: Track.Source[] = [Track.Source.ScreenShare, Track.Source.ScreenShareAudio];

function trackOf(participant: Participant, source: Track.Source, self: boolean) {
  const publication = participant.getTrackPublication(source);
  if (!publication?.track || publication.isMuted) return undefined;
  return self || publication.isEncrypted ? publication.track : undefined;
}

export const AGENT_VOICE_PREFIX = "agent-voice:";

function agentVoices(participant: Participant): Track[] {
  return [...participant.trackPublications.values()]
    .filter(
      (publication) =>
        publication.kind === Track.Kind.Audio &&
        publication.trackName.startsWith(AGENT_VOICE_PREFIX) &&
        !publication.isMuted &&
        publication.isEncrypted,
    )
    .map((publication) => publication.track)
    .filter((track): track is Track => Boolean(track));
}

const noSignals: SignalsView = {
  hands: new Map(),
  deaf: new Set(),
  reactions: new Map(),
};

function handPlaces(hands: ReadonlyMap<string, number>): Map<string, number> {
  const order = [...hands].sort((a, b) => a[1] - b[1] || a[0].localeCompare(b[0]));
  return new Map(order.map(([identity], index) => [identity, index + 1]));
}

function personOf(
  participant: Participant,
  self: boolean,
  watching: boolean,
  signals: SignalsView,
  volume: number,
  places: ReadonlyMap<string, number>,
): CallPerson {
  const shared = participant.getTrackPublication(Track.Source.ScreenShare);
  const audio = self
    ? []
    : [
        ...[Track.Source.Microphone, Track.Source.ScreenShareAudio]
          .map((source) => trackOf(participant, source, false))
          .filter((track): track is Track => Boolean(track)),
        ...agentVoices(participant),
      ];
  return {
    id: participant.identity,
    name: "",
    self,
    speaking: participant.isSpeaking,
    micOn: participant.isMicrophoneEnabled,
    camera: trackOf(participant, Track.Source.Camera, self),
    screen: trackOf(participant, Track.Source.ScreenShare, self),
    sharing: Boolean(shared && !shared.isMuted),
    watching: self || watching,
    weak:
      participant.connectionQuality === ConnectionQuality.Poor ||
      participant.connectionQuality === ConnectionQuality.Lost,
    hand: signals.hands.has(participant.identity),
    handPlace: places.size > 1 ? places.get(participant.identity) : undefined,
    deafened: signals.deaf.has(participant.identity),
    reaction: signals.reactions.get(participant.identity),
    volume,
    audio,
  };
}

function subscribe(publication: RemoteTrackPublication, watched: boolean) {
  const screen = screenSources.includes(publication.source);
  publication.setSubscribed(!screen || watched);
}

const ALONE_WARNING_MS = 4 * 60_000;
const RECONNECT_GRACE_MS = 4000;
const RECOVER_AFTER_MS = 10_000;
const LOWER_HAND_AFTER_MS = 3000;
const FRAME_ASK_GAP_MS = 4000;
const FRAME_QUIET_MS = 30_000;
const FRAME_WARN_AFTER = 3;
const MIC_TRIES = 4;
const removedAttribute = "misty.removed";

const frameError = (error: unknown) =>
  error instanceof Error && /^(InvalidKey|MissingKey)\b/.test(error.message);

const frameSender = (error: unknown) => {
  const identity = (error as { participantIdentity?: unknown }).participantIdentity;
  if (typeof identity === "string" && identity) return identity;
  const message = error instanceof Error ? error.message : "";
  const named =
    / for participant (.+)$/.exec(message) ??
    / key set not found for (.+) at index \d+$/.exec(message);
  return named?.[1] || undefined;
};

const removedFor = (room: Room) => room.localParticipant.attributes[removedAttribute];

const cameraCapture = (maxHeight: number | undefined) =>
  maxHeight
    ? { resolution: { width: Math.round((maxHeight * 16) / 9), height: maxHeight, frameRate: 30 } }
    : undefined;

const fullRoom = (error: unknown) =>
  Boolean(
    error &&
    typeof error === "object" &&
    ((error as { code?: unknown }).code === "room_full" ||
      (error instanceof Error && /max participants|room is full/i.test(error.message))),
  );

function receiveQuality(room: Room, quality: VideoQuality) {
  for (const person of room.remoteParticipants.values())
    for (const publication of person.trackPublications.values())
      if (publication.kind === Track.Kind.Video) publication.setVideoQuality(quality);
}

function encryptionOn(room: Room): Promise<boolean> {
  if (room.isE2EEEnabled) return Promise.resolve(true);
  return new Promise((resolve) => {
    const done = (on: boolean) => {
      clearTimeout(timer);
      room.off(RoomEvent.ParticipantEncryptionStatusChanged, changed);
      resolve(on);
    };
    const changed = (enabled: boolean, participant?: Participant) => {
      if (enabled && participant?.identity === room.localParticipant.identity) done(true);
    };
    const timer = setTimeout(() => done(room.isE2EEEnabled), 10_000);
    room.on(RoomEvent.ParticipantEncryptionStatusChanged, changed);
  });
}

export function useLiveKitCall(call: ActiveCall, maxPeople: number): CallControls {
  const [room, setRoom] = useState<Room | null>(null);
  const [reconnecting, setReconnecting] = useState(false);
  const [audioBlocked, setAudioBlocked] = useState(false);
  const [signals, setSignals] = useState<CallSignals | null>(null);
  const [volumes, setVolumes] = useState<ReadonlyMap<string, number>>(new Map());
  const [silentMic, setSilentMic] = useState(false);
  const [offerLowerHand, setOfferLowerHand] = useState(false);
  const [micTrackVersion, setMicTrackVersion] = useState(0);
  const noiseReduction = useSavedNoiseReduction((state) => state.value);
  const micWanted = useRef<boolean | null>(null);
  const micSettling = useRef(false);
  const preDeafenMic = useRef<boolean | null>(null);
  const deafWanted = useRef(false);
  const maxPeopleRef = useRef(maxPeople);
  maxPeopleRef.current = maxPeople;
  const prefetchedRef = useRef(call.prefetched);
  const maxVideoHeightRef = useRef<number | undefined>(undefined);
  prefetchedRef.current = call.prefetched;
  const signalsRef = useRef<CallSignals | null>(null);
  const carried = useRef<{ room: Room; hand: boolean } | null>(null);
  const [, setVersion] = useState(0);
  const bump = useCallback(() => setVersion((n) => n + 1), []);
  const { room: roomName, key, video } = call;
  const [baseKey, setBaseKey] = useState(key);
  const baseKeyNow = useRef(baseKey);
  baseKeyNow.current = baseKey;
  const moderatedSpace = call.place.kind === "voice" ? call.place.spaceId : "";
  const startMuted = Boolean(call.muted);
  const watching = useRef(new Set<string>());
  const screenAudio = useRef<Promise<(() => Promise<void>) | undefined> | undefined>(undefined);
  const stopScreenAudio = useCallback(async () => {
    const stopping = screenAudio.current;
    screenAudio.current = undefined;
    const stop = await stopping;
    await stop?.();
  }, []);
  const settleMic = useCallback(
    async (room: Room, sound = true) => {
      if (micSettling.current) return;
      micSettling.current = true;
      try {
        for (
          let tries = 0;
          tries < MIC_TRIES &&
          micWanted.current !== null &&
          room.localParticipant.isMicrophoneEnabled !== micWanted.current;
          tries++
        ) {
          const on = micWanted.current;
          try {
            await room.localParticipant.setMicrophoneEnabled(on);
          } catch (error) {
            micWanted.current = room.localParticipant.isMicrophoneEnabled;
            throw error;
          }
          if (sound) playCallSound(on ? "unmute" : "mute");
          bump();
        }
      } finally {
        micSettling.current = false;
      }
    },
    [bump],
  );

  useEffect(() => {
    const useE2EE = !roomName.startsWith("space:");
    if (useE2EE && !isE2EESupported()) {
      useCallStore.getState().leave();
      return;
    }
    const watched = watching.current;
    let cancelled = false;
    micWanted.current = null;
    deafWanted.current = false;
    const worker = useE2EE
      ? new Worker(new URL("livekit-client/e2ee-worker", import.meta.url), {
          type: "module",
        })
      : undefined;
    const keyProvider = useE2EE ? new CallKeyProvider() : undefined;
    let keys: KeyRotation | undefined;
    let live = false;
    let aloneTimer: ReturnType<typeof setTimeout> | undefined;
    let reconnectTimer: ReturnType<typeof setTimeout> | undefined;
    let recoverTimer: ReturnType<typeof setTimeout> | undefined;
    let steppedDown = false;
    let lastFrameError = 0;
    let lastFrameAsk = 0;
    let frameAsks = 0;
    let frameWarned = false;
    const qualityChanged = (quality: ConnectionQuality, participant: Participant) => {
      bump();
      if (participant.identity !== room.localParticipant.identity) return;
      const poor = quality === ConnectionQuality.Poor || quality === ConnectionQuality.Lost;
      if (poor) {
        clearTimeout(recoverTimer);
        recoverTimer = undefined;
        if (!steppedDown) {
          steppedDown = true;
          receiveQuality(room, VideoQuality.LOW);
        }
      } else if (steppedDown && !recoverTimer) {
        recoverTimer = setTimeout(() => {
          recoverTimer = undefined;
          steppedDown = false;
          receiveQuality(room, VideoQuality.HIGH);
        }, RECOVER_AFTER_MS);
      }
    };
    const watchAlone = () => {
      const alone = live && room.remoteParticipants.size === 0;
      if (!alone) {
        clearTimeout(aloneTimer);
        aloneTimer = undefined;
      } else if (!aloneTimer) {
        aloneTimer = setTimeout(() => {
          if (!cancelled)
            notify({ message: "You’re the only one here. The call ends in a minute." });
        }, ALONE_WARNING_MS);
      }
    };
    const chosen = (kind: CallDeviceKind) => savedCallDevice[kind].getState().value || undefined;
    const room = new Room({
      adaptiveStream: true,
      dynacast: true,
      webAudioMix: true,
      ...(useE2EE && keyProvider && worker ? { e2ee: { keyProvider, worker } } : {}),
      audioCaptureDefaults: {
        deviceId: chosen("audioinput"),
        // WebRTC built-in NS is kept off so RNNoise handles noise reduction cleanly without double-NS.
        noiseSuppression: false,
        echoCancellation: true,
        autoGainControl: true,
      },
      videoCaptureDefaults: { deviceId: chosen("videoinput") },
      audioOutput: { deviceId: chosen("audiooutput") },
      publishDefaults: {
        videoCodec: "vp9",
        backupCodec: { codec: "vp8" },
        audioPreset: { maxBitrate: 24_000 },
        dtx: true,
        red: true,
        stopMicTrackOnMute: true,
        screenShareEncoding: { maxBitrate: 3_000_000, maxFramerate: 30 },
      },
    });
    setBaseKey(key);
    setRoom(room);
    const fail = (message: string) => {
      if (cancelled) return;
      notify({ message, tone: "error" });
      useCallStore.getState().leave();
    };
    const keyed = () => Boolean(keys?.keyed);
    const subscribeAll = () => {
      if (cancelled || !keyed()) return;
      for (const person of room.remoteParticipants.values())
        for (const publication of person.trackPublications.values())
          subscribe(publication, watching.current.has(person.identity));
      bump();
    };
    const encryptionFailed = (error: unknown) => {
      if (cancelled) return;
      if (!frameError(error)) {
        console.error("The call's encryption reported a problem:", error);
        return;
      }
      const now = Date.now();
      if (now - lastFrameError > FRAME_QUIET_MS) frameAsks = 0;
      lastFrameError = now;
      if (!keys?.keyed || now - lastFrameAsk < FRAME_ASK_GAP_MS) return;
      lastFrameAsk = now;
      frameAsks += 1;
      keys.ask();
      const who = frameSender(error);
      const known =
        who && (who === room.localParticipant.identity || room.remoteParticipants.has(who))
          ? who
          : undefined;
      keys.refresh(known);
      if (known) keys.check(known);
      if (frameAsks >= FRAME_WARN_AFTER && !frameWarned) {
        frameWarned = true;
        notify({
          message: "Someone in the call can’t be heard or seen on this computer.",
          tone: "error",
        });
      }
    };
    let othersHere = 0;
    const onJoined = () => {
      othersHere = room.remoteParticipants.size;
      useCallStore.getState().setAnswered();
      if (live) playCallSound("personJoined");
      watchAlone();
      bump();
    };
    const onLeft = () => {
      othersHere = room.remoteParticipants.size;
      if (live) playCallSound("personLeft");
      watchAlone();
      bump();
    };
    room
      .on(RoomEvent.ParticipantConnected, onJoined)
      .on(RoomEvent.ParticipantDisconnected, onLeft)
      .on(
        RoomEvent.TrackPublished,
        (publication: RemoteTrackPublication, person: RemoteParticipant) => {
          if (keyed()) subscribe(publication, watching.current.has(person.identity));
          if (steppedDown && publication.kind === Track.Kind.Video)
            publication.setVideoQuality(VideoQuality.LOW);
          bump();
        },
      )
      .on(
        RoomEvent.TrackUnpublished,
        (publication: RemoteTrackPublication, person: RemoteParticipant) => {
          if (publication.source === Track.Source.ScreenShare)
            watching.current.delete(person.identity);
          bump();
        },
      )
      .on(RoomEvent.TrackSubscribed, bump)
      .on(RoomEvent.TrackUnsubscribed, bump)
      .on(RoomEvent.TrackMuted, bump)
      .on(RoomEvent.TrackUnmuted, bump)
      .on(RoomEvent.LocalTrackPublished, (publication: LocalTrackPublication) => {
        const track = publication.track;
        if (publication.source === Track.Source.Microphone && track instanceof LocalAudioTrack)
          void applyNoiseReduction(track, useSavedNoiseReduction.getState().value)
            .then(() => setMicTrackVersion((v) => v + 1))
            .catch(() => notify({ message: "Noise reduction couldn’t start.", tone: "error" }));
        bump();
      })
      .on(RoomEvent.LocalTrackUnpublished, (publication: LocalTrackPublication) => {
        if (publication.source === Track.Source.ScreenShare) void stopScreenAudio();
        bump();
      })
      .on(RoomEvent.ActiveSpeakersChanged, (speakers: Participant[]) => {
        useCallStore.getState().setSpeaking(speakers.map((speaker) => speaker.identity).sort());
        bump();
      })
      .on(RoomEvent.ConnectionQualityChanged, qualityChanged)
      .on(RoomEvent.AudioPlaybackStatusChanged, () => {
        if (!cancelled) setAudioBlocked(!room.canPlaybackAudio);
      })
      .on(RoomEvent.SignalReconnecting, () => {
        clearTimeout(reconnectTimer);
        reconnectTimer = setTimeout(() => {
          if (!cancelled) setReconnecting(true);
        }, RECONNECT_GRACE_MS);
      })
      .on(RoomEvent.Reconnecting, () => {
        clearTimeout(reconnectTimer);
        reconnectTimer = setTimeout(() => {
          if (!cancelled) setReconnecting(true);
        }, RECONNECT_GRACE_MS);
      })
      .on(RoomEvent.Reconnected, () => {
        clearTimeout(reconnectTimer);
        reconnectTimer = undefined;
        setReconnecting(false);
        // Let key_rotation's keyed callback re-subscribe if keys need refresh;
        // otherwise subscribe right away on fast ICE-only reconnects.
        if (keyed()) subscribeAll();
      })
      .on(RoomEvent.MediaDevicesError, (error: Error) => {
        if (!cancelled)
          notify({
            message: microphoneFailure(error, "A media device stopped working."),
            tone: "error",
          });
      })
      .on(RoomEvent.TrackSubscriptionFailed, () => {
        if (!cancelled) bump();
      })
      .on(RoomEvent.EncryptionError, encryptionFailed)
      .on(RoomEvent.Disconnected, (reason?: DisconnectReason) => {
        if (cancelled) return;
        if (reason === DisconnectReason.ROOM_DELETED) {
          notify({
            message: othersHere
              ? "The call ended."
              : "The call ended because no one else was in it.",
          });
        } else if (reason === DisconnectReason.PARTICIPANT_REMOVED) {
          notify({
            message:
              removedFor(room) === "space"
                ? "You’re no longer in this Space’s call."
                : "A moderator removed you from the call.",
          });
        } else if (reason === DisconnectReason.DUPLICATE_IDENTITY) {
          notify({ message: "You joined this call from another device." });
        } else if (reason === DisconnectReason.SERVER_SHUTDOWN) {
          notify({ message: "The voice server restarted. Try rejoining.", tone: "error" });
        }
        useCallStore.getState().leave();
      });

    void (async () => {
      try {
        if (useE2EE && keyProvider) {
          await keyProvider.remember(key, 0);
          keyProvider.use(0);
          await room.setE2EEEnabled(true);
        }
        const prefetched = prefetchedRef.current;
        prefetchedRef.current = undefined;
        const { token, url, max_video_height } = prefetched ?? (await callAPI.callToken(roomName));
        maxVideoHeightRef.current = max_video_height;
        if (cancelled) return;
        await room.connect(url, token, { autoSubscribe: !useE2EE });
        othersHere = room.remoteParticipants.size;
        if (cancelled) return;
        if (useE2EE && (!(await encryptionOn(room)) || cancelled)) {
          fail("The call couldn’t be encrypted, so it ended.");
          return;
        }
        const limit = maxPeopleRef.current;
        if (room.remoteParticipants.size + 1 > limit) {
          fail(`A call holds at most ${limit} people.`);
          return;
        }
        if (useE2EE && keyProvider) {
          const started = await startKeyRotation(room, keyProvider, key, {
            keyed: subscribeAll,
            base: (next) => {
              if (cancelled) return;
              signalsRef.current?.setKey(next);
              setBaseKey(next);
            },
          });
          if (cancelled) return started.stop();
          keys = started;
          await started.ready;
          if (cancelled) return;
          subscribeAll();
        }
        setAudioBlocked(!room.canPlaybackAudio);
        if (room.remoteParticipants.size) useCallStore.getState().setAnswered();
        useCallStore.getState().setLive();
        live = true;
        playCallSound("join");
        watchAlone();
        const remembered = useSavedCallAudio.getState().value;
        const quiet = startMuted || remembered.muted;
        if (remembered.deafened) {
          deafWanted.current = true;
          signalsRef.current?.setDeaf(true);
        }
        const mediaTasks: Promise<unknown>[] = [];
        if (!quiet) {
          micWanted.current = true;
          mediaTasks.push(
            settleMic(room, false)
              .then(() => {
                if (cancelled)
                  void room.localParticipant.setMicrophoneEnabled(false).catch(() => undefined);
              })
              .catch((error: unknown) => {
                if (!cancelled)
                  notify({
                    message: microphoneFailure(
                      error,
                      "Your microphone couldn’t be turned on, so you joined muted.",
                    ),
                    tone: "error",
                  });
              }),
          );
        }
        if (video && !cancelled) {
          mediaTasks.push(
            room.localParticipant
              .setCameraEnabled(true, cameraCapture(maxVideoHeightRef.current))
              .then(() => {
                if (cancelled)
                  void room.localParticipant.setCameraEnabled(false).catch(() => undefined);
              })
              .catch(() => {
                if (!cancelled)
                  notify({
                    message: "Your camera couldn’t be turned on, so you joined with sound only.",
                    tone: "error",
                  });
              }),
          );
        }
        if (mediaTasks.length) await Promise.all(mediaTasks);
        if (!cancelled) bump();
      } catch (error) {
        console.error("The call couldn't connect:", error);
        const full =
          fullRoom(error) ||
          (error instanceof ConnectionError &&
            !cancelled &&
            (await callAPI.callToken(roomName).then(() => false, fullRoom)));
        fail(
          full
            ? "This call is full."
            : callLimitReached(error)
              ? "You’ve used this month’s call time."
              : "The call couldn’t connect.",
        );
      }
    })();

    return () => {
      cancelled = true;
      setReconnecting(false);
      setAudioBlocked(false);
      setVolumes(new Map());
      if (live) playCallSound("leave");
      watched.clear();
      clearTimeout(aloneTimer);
      clearTimeout(reconnectTimer);
      clearTimeout(recoverTimer);
      keys?.stop();
      void stopScreenAudio();
      suspendNoiseReductionContext();
      setRoom(null);
      void room.disconnect().finally(() => worker?.terminate());
    };
  }, [roomName, key, video, startMuted, bump, stopScreenAudio, settleMic]);

  useEffect(() => {
    if (moderatedSpace) prepareVoiceModerators(moderatedSpace);
  }, [moderatedSpace]);

  useEffect(() => {
    if (!room) return;
    const made = new CallSignals(
      room,
      baseKeyNow.current,
      {
        changed: bump,
        lowered: () => notify({ message: "A moderator lowered your hand." }),
        muted: () => {
          micWanted.current = false;
          useSavedCallAudio.getState().set((current) => ({ ...current, muted: true }));
          notify({ message: "A moderator muted you." });
        },
      },
      moderatedSpace ? (identity) => moderatesVoice(moderatedSpace, identity) : undefined,
    );
    signalsRef.current = made;
    setSignals(made);
    const before = carried.current?.room === room ? carried.current : null;
    carried.current = null;
    if (deafWanted.current) made.setDeaf(true);
    if (before?.hand) made.setHand(true);
    return () => {
      const view = made.current();
      const me = room.localParticipant.identity;
      carried.current = { room, hand: view.hands.has(me) };
      made.dispose();
      if (signalsRef.current === made) signalsRef.current = null;
      setSignals(null);
    };
  }, [room, moderatedSpace, bump]);

  useEffect(() => {
    signals?.setKey(baseKey);
  }, [signals, baseKey]);

  const view = signals?.current() ?? noSignals;
  const self = room?.localParticipant.identity ?? "";
  const deafened = view.deaf.has(self);
  const places = handPlaces(view.hands);
  const handUp = view.hands.has(self);
  const selfSpeaking = Boolean(room?.localParticipant.isSpeaking);
  const micTrack = room?.localParticipant.getTrackPublication(Track.Source.Microphone)?.track;
  const micLive = Boolean(room?.localParticipant.isMicrophoneEnabled);
  useEffect(() => {
    setSilentMic(false);
    if (!(micTrack instanceof LocalAudioTrack) || !micLive) return;
    let analyser: ReturnType<typeof createAudioAnalyser>;
    try {
      analyser = createAudioAnalyser(micTrack, { fftSize: 256, smoothingTimeConstant: 0.7 });
    } catch {
      return;
    }
    let quiet = 0;
    // An analyser offers no event for level changes, so the mic's level is read once a second.
    const timer = setInterval(() => {
      quiet = analyser.calculateVolume() < 0.0001 ? quiet + 1 : 0;
      setSilentMic(quiet >= 6);
    }, 1000);
    return () => {
      clearInterval(timer);
      void analyser.cleanup();
    };
  }, [micTrack, micLive, micTrackVersion]);
  useEffect(() => {
    if (!handUp) setOfferLowerHand(false);
    if (!handUp || !selfSpeaking) return;
    const timer = setTimeout(() => setOfferLowerHand(true), LOWER_HAND_AFTER_MS);
    return () => clearTimeout(timer);
  }, [handUp, selfSpeaking]);
  const people: CallPerson[] = room
    ? [
        personOf(room.localParticipant, true, true, view, 1, places),
        ...[...room.remoteParticipants.values()].map((person) =>
          personOf(
            person,
            false,
            watching.current.has(person.identity),
            view,
            volumes.get(person.identity) ?? 1,
            places,
          ),
        ),
      ]
    : [];
  const local = room?.localParticipant;
  const run = (work: (room: Room) => Promise<unknown>, failed: string) => {
    if (!room) return;
    void work(room)
      .then(bump)
      .catch(() => notify({ message: failed, tone: "error" }));
  };
  const micOn = Boolean(local?.isMicrophoneEnabled);
  useEffect(() => {
    if (!room) return;
    useCallStore.setState({
      mic: {
        on: micOn,
        set: (on) => {
          micWanted.current = on;
          useSavedCallAudio.getState().set((current) => ({ ...current, muted: !on }));
          void settleMic(room).catch((error: unknown) =>
            notify({
              message: microphoneFailure(error, "The microphone couldn’t be turned on."),
              tone: "error",
            }),
          );
        },
      },
    });
  }, [room, micOn, settleMic]);
  const controls: CallControls = {
    room,
    people,
    baseKey,
    micOn,
    cameraOn: Boolean(local?.isCameraEnabled),
    screenOn: Boolean(local?.isScreenShareEnabled),
    reconnecting,
    audioBlocked,
    deafened,
    handUp,
    noiseReduction,
    silentMic,
    offerLowerHand: offerLowerHand && handUp,
    startAudio: () => {
      if (!room) return;
      void room
        .startAudio()
        .then(() => setAudioBlocked(!room.canPlaybackAudio))
        .catch(() => undefined);
    },
    toggleDeafen: () => {
      if (!room) return;
      const on = !deafened;
      deafWanted.current = on;
      signals?.setDeaf(on);
      useSavedCallAudio.getState().set((current) => ({ ...current, deafened: on }));
      if (on) {
        preDeafenMic.current = room.localParticipant.isMicrophoneEnabled;
        if (room.localParticipant.isMicrophoneEnabled) {
          micWanted.current = false;
          void settleMic(room, false).catch(() => undefined);
        }
      } else if (preDeafenMic.current) {
        preDeafenMic.current = null;
        micWanted.current = true;
        void settleMic(room, false).catch(() => undefined);
      }
      playCallSound(on ? "mute" : "unmute");
    },
    toggleHand: () => signals?.setHand(!handUp),
    lowerHandOf: (personId) => signals?.lowerHandOf(personId),
    moderate: (personId, action) => {
      void callAPI
        .moderateCall(roomName, action, personId)
        .then(() => {
          if (action === "mute") signals?.tellMuted(personId);
        })
        .catch(() =>
          notify({
            message:
              action === "mute"
                ? "They couldn’t be muted."
                : "They couldn’t be removed from the call.",
            tone: "error",
          }),
        );
    },
    react: (emoji) => signals?.react(emoji),
    setNoiseReduction: (on) => {
      useSavedNoiseReduction.getState().set(on);
      run(async (room) => {
        const track = room.localParticipant.getTrackPublication(Track.Source.Microphone)?.track;
        if (!(track instanceof LocalAudioTrack)) return;
        // Stop RNNoise BEFORE restarting the track to avoid wasteful double processor init.
        // Keep browser NS off in both states (RNNoise handles NR when on; off means fully raw).
        if (!on) await applyNoiseReduction(track, false);
        await track.restartTrack({
          deviceId: savedCallDevice.audioinput.getState().value || undefined,
          noiseSuppression: false,
          echoCancellation: true,
          autoGainControl: true,
        });
        if (on) await applyNoiseReduction(track, true);
        setMicTrackVersion((v) => v + 1);
      }, "Noise reduction couldn’t be changed.");
    },
    setVolume: (personId, volume) => {
      const person = room?.remoteParticipants.get(personId);
      if (!person) return;
      person.setVolume(volume);
      // Also apply volume to screen-share audio and any agent-voice tracks for this participant.
      if (person.getTrackPublication(Track.Source.ScreenShareAudio)?.track) {
        person.setVolume(volume, Track.Source.ScreenShareAudio);
      }
      for (const pub of person.trackPublications.values()) {
        if (
          pub.kind === Track.Kind.Audio &&
          pub.trackName.startsWith(AGENT_VOICE_PREFIX) &&
          pub.track &&
          typeof (pub.track as { setVolume?: unknown }).setVolume === "function"
        ) {
          (pub.track as unknown as { setVolume(v: number): void }).setVolume(volume);
        }
      }
      setVolumes((current) => new Map(current).set(personId, volume));
    },
    activeDevice: (kind) => room?.getActiveDevice(kind) || savedCallDevice[kind].getState().value,
    pickDevice: (kind, deviceId) => {
      if (kind === "audiooutput") {
        void rememberSpeaker(deviceId);
        if (!canPickSpeaker()) return;
      } else savedCallDevice[kind].getState().set(deviceId);
      run(
        async (room) => {
          await room.switchActiveDevice(kind, deviceId || "default", Boolean(deviceId));
          if (kind === "audioinput") setMicTrackVersion((v) => v + 1);
        },
        kind === "videoinput"
          ? "That camera couldn’t be used."
          : kind === "audioinput"
            ? "That microphone couldn’t be used."
            : "That speaker couldn’t be used.",
      );
    },
    toggleMic: () => {
      if (!room) return;
      const on = micSettling.current
        ? !micWanted.current
        : !room.localParticipant.isMicrophoneEnabled;
      useSavedCallAudio.getState().set((current) => ({ ...current, muted: !on }));
      micWanted.current = on;
      void settleMic(room).catch((error: unknown) =>
        notify({
          message: microphoneFailure(error, "The microphone couldn’t be turned on."),
          tone: "error",
        }),
      );
    },
    toggleCamera: () =>
      run(
        (room) =>
          room.localParticipant.setCameraEnabled(
            !room.localParticipant.isCameraEnabled,
            cameraCapture(maxVideoHeightRef.current),
          ),
        "The camera couldn’t be turned on.",
      ),
    toggleScreen: (preset) =>
      run(async (room) => {
        if (room.localParticipant.isScreenShareEnabled) {
          await stopScreenAudio();
          await room.localParticipant.setScreenShareEnabled(false);
          return;
        }
        const wantAudio = preset?.audio ?? true;
        const isNonMacDesktop =
          typeof navigator !== "undefined" && /Windows|Linux/i.test(navigator.userAgent);
        const dims =
          preset?.resolution === "1440p"
            ? { width: 2560, height: 1440 }
            : preset?.resolution === "720p"
              ? { width: 1280, height: 720 }
              : { width: 1920, height: 1080 };
        const cap = maxVideoHeightRef.current;
        const capped =
          cap && dims.height > cap ? { width: Math.round((cap * 16) / 9), height: cap } : dims;
        const fps = preset?.fps ?? 30;
        const captureOptions: ScreenShareCaptureOptions = {
          audio: isNonMacDesktop ? wantAudio : false,
          resolution: { ...capped, frameRate: fps },
          contentHint: preset?.contentHint ?? "detail",
        };
        let pub: LocalTrackPublication | undefined;
        try {
          pub = await room.localParticipant.setScreenShareEnabled(true, captureOptions);
        } catch (error: unknown) {
          // User cancelling the OS screen picker is intentional, not an error.
          if (error instanceof Error && error.name === "NotAllowedError") return;
          throw error;
        }
        if (!pub && !room.localParticipant.isScreenShareEnabled) return;
        if (!wantAudio || isNonMacDesktop) return;
        const sending = shareScreenAudio(room, () => {
          if (screenAudio.current === sending) screenAudio.current = undefined;
          notify({ message: "Your screen’s sound stopped.", tone: "error" });
          bump();
        }).catch((error: unknown) => {
          console.error("The screen's sound couldn't be shared:", error);
          if (screenAudio.current === sending) screenAudio.current = undefined;
          notify({ message: "Your screen’s sound couldn’t be shared.", tone: "error" });
          return undefined;
        });
        screenAudio.current = sending;
        await sending;
      }, "The screen couldn’t be shared."),
    watch: (personId, on) => {
      const person = room?.remoteParticipants.get(personId);
      if (!person) return;
      if (on) watching.current.add(personId);
      else watching.current.delete(personId);
      for (const source of screenSources) person.getTrackPublication(source)?.setSubscribed(on);
      bump();
    },
    leave: () => useCallStore.getState().leave(),
  };
  const latest = useRef(controls);
  latest.current = controls;
  useEffect(() => {
    if (!room) return;
    useCallStore.setState({
      audio: {
        micOn,
        deafened,
        noiseReduction,
        toggleMic: () => latest.current.toggleMic(),
        toggleDeafen: () => latest.current.toggleDeafen(),
        setNoiseReduction: (on) => latest.current.setNoiseReduction(on),
        activeDevice: (kind) => latest.current.activeDevice(kind),
        pickDevice: (kind, deviceId) => latest.current.pickDevice(kind, deviceId),
      },
    });
  }, [room, micOn, deafened, noiseReduction]);
  return controls;
}
