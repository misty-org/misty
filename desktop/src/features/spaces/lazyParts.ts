/** What the app loads from Spaces only when it is needed, so none of it is part of startup. */
export const loadCallDock = () => import("./voice/calls/CallDock");
export const loadCallView = () => import("./voice/calls/CallView");
export const loadScreenAudio = () => import("./voice/calls/screenAudio");
export const loadVoiceChannelPage = () => import("./voice/calls/VoiceChannelPage");
export const loadTrackerInbox = () => import("./tasks/trackers/TrackerInbox");
