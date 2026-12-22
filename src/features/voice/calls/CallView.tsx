import { useEffect, useRef, useState, type ReactNode } from "react";
import { useLocation } from "react-router-dom";
import {
  Bot,
  BotOff,
  Captions,
  EyeOff,
  Hand,
  Headphones,
  HeadphoneOff,
  Maximize,
  Mic,
  MicOff,
  Minimize,
  MessageCircle,
  MonitorUp,
  PictureInPicture2,
  Video,
  VideoOff,
} from "lucide-react";
import {
  useTouch,
  Avatar,
  AvatarFallback,
  AvatarImage,
  Button,
  CallBar,
  CallControl,
  CallLeave,
  CallReactions,
  CallStage,
  CallTile,
  FloatingPip,
  IconButton,
  MenuCheckItem,
  MenuItem,
  MenuRadioGroup,
  MenuRadioItem,
  MenuSeparator,
  notify,
  Text,
  ToolbarDivider,
  ZoomControl,
} from "@misty/ui";
import { useMemberPicture, useSpaceCan } from "@/features/spaces";
import { avatarOutline } from "@/shared/lib/avatar_decoration";
import { personTone } from "@/shared/lib/person_tone";
import { personInitials } from "@/shared/lib/person_initials";
import { OwnCallFace, useOwnCallName } from "./OwnCallFace";
import { useCallSession } from "./call_session_store";
import type { CallPerson, CallVideo, ScreenSharePreset } from "./use_live_kit_call";
import { CallFullscreenFrame } from "./CallFullscreenFrame";
import { DeviceChoices } from "./DeviceChoices";
import { MicrophoneMenu, SpeakerMenu } from "./CallAudioControls";
import { callReactions } from "./call_reactions";
import { CallPersonMenu } from "./CallPersonMenu";
import { featured, useStableOrder } from "./call_stage_order";
import { CallTranscriptDrawer } from "./CallTranscriptDrawer";
import { useCallTranscriptStore } from "./call_transcript_store";

const playing = new Map<CallVideo, HTMLVideoElement>();

function TrackVideo({ track }: { track: CallVideo; self?: boolean }) {
  const ref = useRef<HTMLVideoElement>(null);
  useEffect(() => {
    const element = ref.current;
    if (!element) return;
    track.attach(element);
    playing.set(track, element);
    return () => {
      track.detach(element);
      if (playing.get(track) === element) playing.delete(track);
    };
  }, [track]);
  return <video ref={ref} autoPlay playsInline muted aria-hidden="true" />;
}

function Face({ person, name }: { person: CallPerson; name: string }) {
  const face = useCallSession((state) => state.faceOf(person.id));
  const picture = useMemberPicture(person.id, face?.avatar_version ?? 0);
  return (
    <Avatar size="xl" tone={personTone(person.id)} outline={avatarOutline(face?.avatar_decoration)}>
      {picture ? <AvatarImage src={picture} alt="" /> : null}
      <AvatarFallback>{personInitials(name)}</AvatarFallback>
    </Avatar>
  );
}

const zoomLevels = [1, 1.5, 2, 3];

export function CallStageView() {
  const touch = useTouch();
  const where = useCallSession((state) => state.where);
  const controls = useCallSession((state) => state.controls);
  const nameOf = useCallSession((state) => state.nameOf);
  const pinned = useCallSession((state) => state.pinned);
  const fullscreen = useCallSession((state) => state.fullscreen);
  const devicesOpen = useCallSession((state) => state.devicesOpen);
  const screenZoom = useCallSession((state) => state.screenZoom);
  const [selectedSharerId, setSelectedSharerId] = useState<string | null>(null);
  const [screenPreset, setScreenPreset] = useState<Required<ScreenSharePreset>>({
    resolution: "1080p",
    fps: 30,
    contentHint: "detail",
    audio: true,
  });
  const ownName = useOwnCallName();
  const orchestrator = useCallSession((state) => state.orchestrator);
  const transcriptOpen = useCallTranscriptStore((state) => state.open);
  const toggleTranscript = useCallTranscriptStore((state) => state.toggleOpen);
  const live = Boolean(where?.live);
  const canShow = where?.canShow ?? true;
  const voiceSpaceId = where?.voiceSpaceId;
  const moderator = useSpaceCan(voiceSpaceId ?? "", "members.remove");
  const everyone = controls?.people ?? [];
  const sharers = everyone.filter((person) => !person.self && person.sharing);
  const sharer = sharers.find((person) => person.id === selectedSharerId) ?? sharers[0];
  const sharerId = sharer?.id ?? null;
  useEffect(() => {
    useCallSession.getState().setScreenZoom(1);
  }, [sharerId]);
  const pickedNow = everyone.find((person) => person.id === pinned);
  const sharingNow = sharers.length > 0;
  const ordered = useStableOrder(everyone, Boolean(pickedNow || sharingNow));
  if (!controls) return null;
  const people = ordered;
  const { pin, setFullscreen, setDevicesOpen, setScreenZoom } = useCallSession.getState();
  const label = (person: CallPerson) =>
    person.self ? ownName || nameOf(person.id) : nameOf(person.id);

  const tile = (person: CallPerson, focused: boolean) => (
    <CallTile
      key={person.id}
      name={label(person)}
      speaking={person.speaking}
      muted={!person.micOn}
      deafened={person.deafened}
      weak={person.weak}
      hand={person.hand}
      handPlace={person.handPlace}
      reaction={person.reaction}
      picture={person.camera ? <TrackVideo track={person.camera} self={person.self} /> : undefined}
      mirror={person.self}
      onDoubleClick={people.length > 1 ? () => pin(focused ? null : person.id) : undefined}
      face={
        person.self ? <OwnCallFace id={person.id} /> : <Face person={person} name={label(person)} />
      }
      actions={
        people.length > 1 ? (
          <CallPersonMenu
            person={person}
            controls={controls}
            focused={focused}
            onFocus={() => pin(focused ? null : person.id)}
            moderator={moderator && Boolean(voiceSpaceId)}
          />
        ) : undefined
      }
    />
  );

  const picked = people.find((person) => person.id === pinned);
  let focus: ReactNode;
  if (picked) focus = tile(picked, true);
  else if (sharer?.watching && sharer.screen)
    focus = (
      <CallTile
        name={`${label(sharer)}’s screen`}
        fit="contain"
        zoom={screenZoom}
        picture={<TrackVideo track={sharer.screen} self={false} />}
        actions={
          <>
            {sharers.length > 1
              ? sharers.map((item) => (
                  <Button
                    key={item.id}
                    size="sm"
                    variant={item.id === sharer.id ? "primary" : "secondary"}
                    onClick={() => setSelectedSharerId(item.id)}
                  >
                    {label(item)}
                  </Button>
                ))
              : null}
            <ZoomControl
              value={`${Math.round(screenZoom * 100)}%`}
              canZoomOut={screenZoom > zoomLevels[0]}
              canZoomIn={screenZoom < zoomLevels[zoomLevels.length - 1]}
              onZoomOut={() =>
                setScreenZoom([...zoomLevels].reverse().find((level) => level < screenZoom) ?? 1)
              }
              onZoomIn={() =>
                setScreenZoom(zoomLevels.find((level) => level > screenZoom) ?? screenZoom)
              }
            >
              {zoomLevels.map((level) => (
                <MenuItem
                  key={level}
                  label={`${level * 100}%`}
                  onSelect={() => setScreenZoom(level)}
                />
              ))}
            </ZoomControl>
            <IconButton label="Stop watching" onClick={() => controls.watch(sharer.id, false)}>
              <EyeOff />
            </IconButton>
          </>
        }
      />
    );
  else if (sharer)
    focus = (
      <CallTile name={`${label(sharer)}’s screen`}>
        <div className="grid justify-items-center gap-3">
          <Face person={sharer} name={label(sharer)} />
          <Text size="meta" tone="muted">{`${label(sharer)} is sharing their screen`}</Text>
          <Button variant="primary" onClick={() => controls.watch(sharer.id, true)}>
            Watch
          </Button>
        </div>
      </CallTile>
    );
  const selfPerson = people.find((person) => person.self);
  const oneOnOne = !focus && people.length === 2 && Boolean(selfPerson);
  const rest = picked
    ? people.filter((person) => person.id !== picked.id)
    : oneOnOne
      ? people.filter((person) => !person.self)
      : people;
  const pipTile = oneOnOne && selfPerson ? tile(selfPerson, false) : undefined;
  const video = featured(people, pinned);
  const pictureInPicture =
    typeof document !== "undefined" && document.pictureInPictureEnabled && video
      ? () => {
          const element = playing.get(video);
          if (element)
            void element
              .requestPictureInPicture()
              .catch(() => notify({ message: "Picture in picture didn't start.", tone: "error" }));
        }
      : undefined;

  return (
    <div className="flex min-h-0 flex-1 flex-col p-3">
      <div className="flex min-h-0 min-w-0 flex-1 gap-3">
        <div
          className={touch && transcriptOpen ? "hidden" : "flex min-h-0 min-w-0 flex-1 flex-col"}
        >
          <CallStage focus={focus} pip={pipTile} dimmed={controls.reconnecting}>
            {rest.map((person) => tile(person, false))}
            {orchestrator?.joined ? (
              <CallTile
                key="orchestrator"
                name={orchestrator.status}
                speaking={orchestrator.speaking}
                face={
                  <Avatar size="xl">
                    <AvatarFallback>{personInitials(orchestrator.name)}</AvatarFallback>
                  </Avatar>
                }
              />
            ) : null}
          </CallStage>
        </div>
        <CallTranscriptDrawer />
      </div>
      <CallBar className={touch ? "flex-wrap" : undefined}>
        <CallControl
          label={controls.micOn ? "Mute" : "Unmute"}
          off={!controls.micOn}
          disabled={!live}
          onClick={controls.toggleMic}
          {...(controls.systemMic
            ? {}
            : {
                menuLabel: "Microphone settings",
                menuOpen: devicesOpen === "audio",
                onMenuOpenChange: (open: boolean) => setDevicesOpen(open ? "audio" : null),
                menu: <MicrophoneMenu audio={controls} />,
              })}
        >
          {controls.micOn ? <Mic /> : <MicOff />}
        </CallControl>
        <CallControl
          label={controls.deafened ? "Undeafen" : "Deafen"}
          off={controls.deafened}
          disabled={!live}
          onClick={controls.toggleDeafen}
          menuLabel="Sound settings"
          menuOpen={devicesOpen === "sound"}
          onMenuOpenChange={(open) => setDevicesOpen(open ? "sound" : null)}
          menu={touch ? undefined : <SpeakerMenu audio={controls} />}
        >
          {controls.deafened ? <HeadphoneOff /> : <Headphones />}
        </CallControl>
        {canShow ? (
          <>
            <CallControl
              label={controls.cameraOn ? "Turn camera off" : "Turn camera on"}
              off={!controls.cameraOn}
              disabled={!live}
              onClick={controls.toggleCamera}
              menuLabel="Cameras"
              menuOpen={devicesOpen === "camera"}
              onMenuOpenChange={(open) => setDevicesOpen(open ? "camera" : null)}
              menu={
                <DeviceChoices
                  kind="videoinput"
                  value={controls.activeDevice("videoinput")}
                  onPick={(deviceId) => controls.pickDevice("videoinput", deviceId)}
                />
              }
            >
              {controls.cameraOn ? <Video /> : <VideoOff />}
            </CallControl>
            {!touch && (
              <CallControl
                label={controls.screenOn ? "Stop sharing" : "Share screen"}
                off={controls.screenOn}
                disabled={!live}
                onClick={() => controls.toggleScreen(screenPreset)}
                menuLabel="Screen share settings"
                menu={
                  <>
                    <MenuRadioGroup
                      value={screenPreset.resolution}
                      onValueChange={(value) =>
                        setScreenPreset((current) => ({
                          ...current,
                          resolution: value as Required<ScreenSharePreset>["resolution"],
                        }))
                      }
                    >
                      <MenuRadioItem value="720p" label="720p" />
                      <MenuRadioItem value="1080p" label="1080p" />
                      <MenuRadioItem value="1440p" label="1440p" />
                    </MenuRadioGroup>
                    <MenuSeparator />
                    <MenuRadioGroup
                      value={String(screenPreset.fps)}
                      onValueChange={(value) =>
                        setScreenPreset((current) => ({
                          ...current,
                          fps: Number(value) as Required<ScreenSharePreset>["fps"],
                        }))
                      }
                    >
                      <MenuRadioItem value="15" label="15 fps" />
                      <MenuRadioItem value="30" label="30 fps" />
                      <MenuRadioItem value="60" label="60 fps" />
                    </MenuRadioGroup>
                    <MenuSeparator />
                    <MenuCheckItem
                      label="Share audio"
                      checked={screenPreset.audio}
                      onCheckedChange={(checked) =>
                        setScreenPreset((current) => ({ ...current, audio: checked }))
                      }
                    />
                  </>
                }
              >
                <MonitorUp />
              </CallControl>
            )}
          </>
        ) : null}
        <IconButton
          label={controls.handUp ? "Lower hand" : "Raise hand"}
          variant={controls.handUp ? "primary" : "secondary"}
          aria-pressed={controls.handUp}
          disabled={!live}
          onClick={controls.toggleHand}
        >
          <Hand />
        </IconButton>
        <CallReactions reactions={callReactions} onPick={controls.react} disabled={!live} />
        {!touch && <ToolbarDivider />}
        {orchestrator ? (
          <>
            {orchestrator.joined ? (
              <IconButton
                label={
                  orchestrator.talking
                    ? `Done talking to ${orchestrator.name}`
                    : `Talk to ${orchestrator.name}`
                }
                variant={orchestrator.talking ? "primary" : "secondary"}
                aria-pressed={orchestrator.talking}
                disabled={!live}
                onClick={orchestrator.talk}
              >
                <MessageCircle />
              </IconButton>
            ) : null}
            <IconButton
              label={
                orchestrator.joined
                  ? `Remove ${orchestrator.name}`
                  : `Add ${orchestrator.name} to the call`
              }
              disabled={!live}
              onClick={orchestrator.joined ? orchestrator.leave : orchestrator.join}
            >
              {orchestrator.joined ? <BotOff /> : <Bot />}
            </IconButton>
          </>
        ) : null}
        <IconButton
          label={transcriptOpen ? "Hide transcript" : "Transcript"}
          variant={transcriptOpen ? "primary" : "secondary"}
          aria-pressed={transcriptOpen}
          onClick={toggleTranscript}
        >
          <Captions />
        </IconButton>
        {!touch && pictureInPicture ? (
          <IconButton label="Picture in picture" onClick={pictureInPicture}>
            <PictureInPicture2 />
          </IconButton>
        ) : null}
        {!touch && (
          <IconButton
            label={fullscreen ? "Exit full screen" : "Full screen"}
            onClick={() => setFullscreen(!fullscreen)}
          >
            {fullscreen ? <Minimize /> : <Maximize />}
          </IconButton>
        )}
        {!touch && <ToolbarDivider />}
        <CallLeave onClick={controls.leave} />
      </CallBar>
    </div>
  );
}

const exitFullscreen = () => useCallSession.getState().setFullscreen(false);

export function CallFullscreen() {
  const fullscreen = useCallSession((state) => state.fullscreen);
  const where = useCallSession((state) => state.where);
  if (!fullscreen || !where) return null;
  return (
    <CallFullscreenFrame title={where.title} onExit={exitFullscreen}>
      <CallStageView />
    </CallFullscreenFrame>
  );
}

export function CallMiniPlayer() {
  const where = useCallSession((state) => state.where);
  const controls = useCallSession((state) => state.controls);
  const pinned = useCallSession((state) => state.pinned);
  const fullscreen = useCallSession((state) => state.fullscreen);
  const corner = useCallSession((state) => state.pipCorner);
  const location = useLocation();
  if (!where || !controls || fullscreen || where.isHome(location)) return null;
  const video = featured(controls.people, pinned);
  const other =
    controls.people.find((person) => !person.self && person.speaking) ??
    controls.people.find((person) => !person.self);
  const self = controls.people.find((person) => person.self);
  let face: ReactNode = null;
  if (other) face = <Face person={other} name={other.name} />;
  else if (self) face = <OwnCallFace id={self.id} />;
  const isSelfVideo = Boolean(self && video && video === self.camera);
  const picture = video ? (
    <TrackVideo track={video} self={isSelfVideo} />
  ) : face ? (
    <span>
      <span className="grid size-full place-items-center">{face}</span>
    </span>
  ) : (
    <span />
  );
  return (
    <div className="pointer-events-auto">
      <FloatingPip
        label="Call"
        picture={picture}
        caption={where.title}
        corner={corner}
        onCornerChange={useCallSession.getState().setPipCorner}
        onOpen={where.open}
        openLabel="Go back to the call"
        actions={
          <>
            <IconButton
              label={controls.micOn ? "Mute" : "Unmute"}
              aria-pressed={!controls.micOn}
              onClick={controls.toggleMic}
            >
              {controls.micOn ? <Mic /> : <MicOff />}
            </IconButton>
            <CallLeave onClick={controls.leave} />
          </>
        }
      />
    </div>
  );
}
