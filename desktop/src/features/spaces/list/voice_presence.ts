import {
  onRealtimeMessage,
  onRealtimeOpen,
  sendRealtimeMessage,
} from "@/api/realtime/realtime_extras";
import { createVoicePresence } from "@misty/work/calls/voice_presence";

const presence = createVoicePresence(sendRealtimeMessage);

export const { useVoicePresence, watchVoicePresence, clearVoicePresence, resetVoicePresence } =
  presence;

onRealtimeMessage("voice", presence.read);
onRealtimeOpen(presence.resume);
