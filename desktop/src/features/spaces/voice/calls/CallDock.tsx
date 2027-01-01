import { MonitorUp, Video, VideoOff } from "lucide-react";
import { CallDockCard, CallLeave, CallReactions, IconButton } from "@misty-ui/desktop";
import { callLine } from "@misty/live/calls/callWords";
import { callReactions } from "@misty/live/calls/callReactions";
import { useCallSession } from "./callSessionStore";

export function CallDock() {
  const where = useCallSession((state) => state.where);
  const controls = useCallSession((state) => state.controls);
  if (!where || !controls) return null;
  const waiting = controls.reconnecting || !where.live;
  const line = callLine(where.live, controls.reconnecting);
  return (
    <div className="flex min-w-0 shrink-0 flex-col" data-sidebar>
      <CallDockCard
        title={where.title}
        line={line}
        state={waiting ? "waiting" : "connected"}
        onOpen={where.open}
      >
        {where.canShow ? (
          <>
            <IconButton
              label={controls.cameraOn ? "Turn camera off" : "Turn camera on"}
              variant={controls.cameraOn ? "secondary" : "quiet"}
              aria-pressed={controls.cameraOn}
              disabled={!where.live}
              onClick={controls.toggleCamera}
            >
              {controls.cameraOn ? <Video /> : <VideoOff />}
            </IconButton>
            <IconButton
              label={controls.screenOn ? "Stop sharing" : "Share screen"}
              variant={controls.screenOn ? "secondary" : "quiet"}
              aria-pressed={controls.screenOn}
              disabled={!where.live}
              onClick={() => controls.toggleScreen()}
            >
              <MonitorUp />
            </IconButton>
          </>
        ) : null}
        <CallReactions
          quiet
          reactions={callReactions}
          onPick={controls.react}
          disabled={!where.live}
        />
        <CallLeave quiet onClick={controls.leave} />
      </CallDockCard>
    </div>
  );
}
