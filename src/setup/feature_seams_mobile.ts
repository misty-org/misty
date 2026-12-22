import { voiceThreadPort } from "@/features/voice";
import { useHostsStore } from "@/features/account";
import {
  installMobileThreadRealtime,
  loadMobileChannelThreads,
  loadMobileThread,
  sendMobileThreadMessage,
  useMobileAgentThreadsStore,
} from "@/mobile/screens/agents/mobile_agent_threads";
import { blankOfficeBytes } from "@misty/ui";
import { blankOfficeFilesPort } from "@/features/spaces";
import { canvasNativeRoutesPort, handleLinks } from "@/features/spaces/canvas";
import { botsPersistencePort, sessionsPersistencePort } from "@/features/sessions/persistence_port";
import {
  mobileServerBotsPersistence,
  mobileServerSessionsPersistence,
} from "@/features/sessions/server_persistence";

sessionsPersistencePort.provide(mobileServerSessionsPersistence);
botsPersistencePort.provide(mobileServerBotsPersistence);
canvasNativeRoutesPort.provide([handleLinks]);
blankOfficeFilesPort.provide({
  createBlankDocxBytes: () => blankOfficeBytes("docs"),
  createBlankXlsxBytes: () => blankOfficeBytes("sheets"),
  createBlankPptxBytes: () => blankOfficeBytes("slides"),
});

voiceThreadPort.provide({
  async open({ spaceId, channelId }) {
    installMobileThreadRealtime();
    const channels = await loadMobileChannelThreads(spaceId, channelId);
    const thread = channels.find((item) => item.main);
    if (!thread) return;
    await loadMobileThread(spaceId, channelId, thread.id);
    return thread.id;
  },
  selectedHost: () => useHostsStore.getState().activeHostId,
  send: (place, text, targetDeviceId) =>
    sendMobileThreadMessage(place.spaceId, place.channelId, place.threadId, text, targetDeviceId),
  messages: (threadId) => useMobileAgentThreadsStore.getState().threads[threadId]?.messages ?? [],
  subscribe: useMobileAgentThreadsStore.subscribe,
});
