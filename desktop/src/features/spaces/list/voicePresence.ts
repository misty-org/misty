import {
  onRealtimeMessage,
  onRealtimeOpen,
  sendRealtimeMessage,
} from "@/api/realtime/realtimeExtras";
import { createVoicePresence } from "@misty/work/calls/voicePresence";

const presence = createVoicePresence(sendRealtimeMessage);

export const { useVoicePresence, watchVoicePresence, clearVoicePresence, resetVoicePresence } =
  presence;

onRealtimeMessage("voice", presence.read);
onRealtimeOpen(presence.resume);
