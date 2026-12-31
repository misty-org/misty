import { useEffect, useState, type ReactNode } from "react";
import {
  EyeOff,
  Hand,
  Headphones,
  HeadphoneOff,
  LayoutGrid,
  Maximize,
  Mic,
  MicOff,
  Minimize,
  MonitorUp,
  PictureInPicture2,
  Video,
  VideoOff,
} from "lucide-react";
import {
  Button,
  CallBar,
  CallControl,
  CallLeave,
  CallReactions,
  CallStage,
  CallTile,
  IconButton,
  MenuItem,
  notify,
  Text,
  ToolbarDivider,
  ZoomControl,
} from "@misty-ui/desktop";
import { peekSpaceConversation, useSpaceCan, useSpaceConversations } from "@/features/spaces";
import { useSavedCameraBackground } from "./callDevices";
import { OwnCallFace, useOwnCallName } from "./OwnCallFace";
import { useCallStore } from "@misty/work/calls/callStore";
import { useCallSession } from "./callSessionStore";
import type { CallPerson, CallVideo, ScreenSharePreset } from "@misty/work/calls/callTypes";
import { MicrophoneMenu, SpeakerMenu } from "./CallAudioControls";
import { callReactions } from "@misty/work/calls/callReactions";
import { CallCameraMenu, CallScreenShareMenu } from "./CallScreenShareMenu";
import { CallPersonMenu } from "./CallPersonMenu";
import { CallFace as Face, CallTrackVideo as TrackVideo, playing } from "./CallWindows";
export { CallFullscreen, CallMiniPlayer, CallWindows } from "./CallWindows";
import { featured, useCallStage } from "@misty/work/calls/callStageOrder";

const zoomLevels = [1, 1.5, 2, 3];

export function CallStageView() {
  const where = useCallSession((state) => state.where);
  const controls = useCallSession((state) => state.controls);
  const nameOf = useCallSession((state) => state.nameOf);
  const pinned = useCallSession((state) => state.pinned);
  const fullscreen = useCallSession((state) => state.fullscreen);
  const devicesOpen = useCallSession((state) => state.devicesOpen);
  const screenZoom = useCallSession((state) => state.screenZoom);
  const [selectedSharerId, setSelectedSharerId] = useState<string | null>(null);
  const [watchAllScreens, setWatchAllScreens] = useState(false);
  const bgPref = useSavedCameraBackground((state) => state.value);
  const [screenPreset, setScreenPreset] = useState<Required<ScreenSharePreset>>({
    resolution: "1080p",
    fps: 30,
    contentHint: "detail",
    audio: true,
  });
  const ownName = useOwnCallName();
  const live = Boolean(where?.live);
  const canShow = where?.canShow ?? true;
  const voiceSpaceId = where?.voiceSpaceId;
  const activeChannelId = useCallStore((state) => state.active?.place.channelId ?? "");
  const voiceChannelId = activeChannelId;
  const channelPerm =
    voiceSpaceId && voiceChannelId
      ? peekSpaceConversation(voiceSpaceId, voiceChannelId)?.permissions
      : undefined;
  const { conversations } = useSpaceConversations(voiceSpaceId ?? "");
  const otherVoiceChannels = conversations
    .filter((c) => c.kind === "voice" && c.id !== voiceChannelId && !c.archived_at)
    .map((c) => ({ id: c.id, title: c.title }));
  const spaceModerator = useSpaceCan(voiceSpaceId ?? "", "voice.mute");
  const spaceDeafen = useSpaceCan(voiceSpaceId ?? "", "voice.deafen");
  const spaceMove = useSpaceCan(voiceSpaceId ?? "", "voice.move");
  const moderator = channelPerm ? channelPerm.includes("voice.mute") : spaceModerator;
  const canDeafen = channelPerm ? channelPerm.includes("voice.deafen") : spaceDeafen;
  const canMove = channelPerm ? channelPerm.includes("voice.move") : spaceMove;
  const everyone = controls?.people ?? [];
  const stage = useCallStage(everyone, pinned, selectedSharerId);
  const { people, sharers, sharer, rest } = stage;
  const sharerId = sharer?.id ?? null;
  useEffect(() => {
    useCallSession.getState().setScreenZoom(1);
  }, [sharerId]);
  useEffect(() => {
    if (sharers.length <= 1 && watchAllScreens) setWatchAllScreens(false);
  }, [sharers.length, watchAllScreens]);
  if (!controls) return null;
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
            canDeafen={canDeafen && Boolean(voiceSpaceId)}
            canMove={canMove && Boolean(voiceSpaceId)}
            moveChannels={otherVoiceChannels}
          />
        ) : undefined
      }
    />
  );

  const popOutScreen = (track: CallVideo | undefined) => {
    if (!track) return;
    const element = playing.get(track);
    if (element && document.pictureInPictureEnabled) {
      void element
        .requestPictureInPicture()
        .catch(() => notify({ message: "Could not pop out screen.", tone: "error" }));
    }
  };

  let focus: ReactNode;
  if (stage.focus?.kind === "person") focus = tile(stage.focus.person, true);
  else if (watchAllScreens && sharers.length > 1) {
    focus = (
      <div className="grid min-h-0 flex-1 grid-cols-1 gap-2 sm:grid-cols-2">
        {sharers.map((item) => (
          <CallTile
            key={item.id}
            name={`${label(item)}’s screen`}
            fit="contain"
            picture={item.screen ? <TrackVideo track={item.screen} self={false} /> : undefined}
            actions={
              <>
                {item.screen &&
                typeof document !== "undefined" &&
                document.pictureInPictureEnabled ? (
                  <IconButton label="Pop out screen" onClick={() => popOutScreen(item.screen)}>
                    <PictureInPicture2 />
                  </IconButton>
                ) : null}
                <Button
                  type="button"
                  size="sm"
                  variant="secondary"
                  onClick={() => {
                    setSelectedSharerId(item.id);
                    setWatchAllScreens(false);
                  }}
                >
                  Focus
                </Button>
                <IconButton label="Stop watching" onClick={() => controls.watch(item.id, false)}>
                  <EyeOff />
                </IconButton>
              </>
            }
          >
            {!item.screen ? (
              <div className="grid justify-items-center gap-2">
                <Text size="meta" tone="muted">{`${label(item)} is sharing`}</Text>
                <Button size="sm" variant="primary" onClick={() => controls.watch(item.id, true)}>
                  Watch
                </Button>
              </div>
            ) : undefined}
          </CallTile>
        ))}
      </div>
    );
  } else if (sharer && stage.focus?.kind === "screen")
    focus = (
      <CallTile
        name={`${label(sharer)}’s screen`}
        fit="contain"
        zoom={screenZoom}
        picture={sharer.screen ? <TrackVideo track={sharer.screen} self={false} /> : undefined}
        actions={
          <>
            {sharers.length > 1 ? (
              <>
                <Button
                  type="button"
                  size="sm"
                  variant="secondary"
                  icon={LayoutGrid}
                  onClick={() => {
                    for (const item of sharers) {
                      if (!item.watching) controls.watch(item.id, true);
                    }
                    setWatchAllScreens(true);
                  }}
                >
                  Watch all
                </Button>
                {sharers.map((item) => (
                  <Button
                    key={item.id}
                    size="sm"
                    variant={item.id === sharer.id ? "primary" : "secondary"}
                    onClick={() => setSelectedSharerId(item.id)}
                  >
                    {label(item)}
                  </Button>
                ))}
              </>
            ) : null}
            {sharer.screen &&
            typeof document !== "undefined" &&
            document.pictureInPictureEnabled ? (
              <IconButton label="Pop out screen" onClick={() => popOutScreen(sharer.screen)}>
                <PictureInPicture2 />
              </IconButton>
            ) : null}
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
  const pipTile = stage.corner ? tile(stage.corner, false) : undefined;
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
        <div className="flex min-h-0 min-w-0 flex-1 flex-col">
          <CallStage focus={focus} pip={pipTile} dimmed={controls.reconnecting}>
            {rest.map((person) => tile(person, false))}
          </CallStage>
        </div>
      </div>
      <CallBar>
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
          menu={<SpeakerMenu audio={controls} />}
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
                <CallCameraMenu
                  activeDevice={controls.activeDevice("videoinput")}
                  onPickDevice={(deviceId) => controls.pickDevice("videoinput", deviceId)}
                  bgPref={bgPref}
                />
              }
            >
              {controls.cameraOn ? <Video /> : <VideoOff />}
            </CallControl>
            <CallControl
              label={controls.screenOn ? "Stop sharing" : "Share screen"}
              off={controls.screenOn}
              disabled={!live}
              onClick={() => controls.toggleScreen(screenPreset)}
              menuLabel="Screen share settings"
              menu={<CallScreenShareMenu preset={screenPreset} onChange={setScreenPreset} />}
            >
              <MonitorUp />
            </CallControl>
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
        <ToolbarDivider />
        {pictureInPicture ? (
          <IconButton label="Picture in picture" onClick={pictureInPicture}>
            <PictureInPicture2 />
          </IconButton>
        ) : null}
        <IconButton
          label={fullscreen ? "Exit full screen" : "Full screen"}
          onClick={() => setFullscreen(!fullscreen)}
        >
          {fullscreen ? <Minimize /> : <Maximize />}
        </IconButton>
        <ToolbarDivider />
        <CallLeave onClick={controls.leave} />
      </CallBar>
    </div>
  );
}
