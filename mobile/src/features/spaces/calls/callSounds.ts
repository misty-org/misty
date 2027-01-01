import type { CallSound } from "@misty/live/calls/callHome";
import { Asset } from "expo-asset";
import { create } from "zustand";
import { persist } from "zustand/middleware";
import { keptOnPhone } from "@/state/kept";
import { playInCall } from "../../../../modules/calls";

const files: Record<CallSound, number> = {
  join: require("../../../../assets/sounds/join.mp3"),
  leave: require("../../../../assets/sounds/leave.mp3"),
  mute: require("../../../../assets/sounds/mute.mp3"),
  unmute: require("../../../../assets/sounds/unmute.mp3"),
  personJoined: require("../../../../assets/sounds/person_joined.mp3"),
  personLeft: require("../../../../assets/sounds/person_left.mp3"),
};

export const callSoundNames: Record<CallSound, string> = {
  join: "Joining",
  leave: "Leaving",
  mute: "Muting",
  unmute: "Unmuting",
  personJoined: "Someone joins",
  personLeft: "Someone leaves",
};

type Setting = { off: CallSound[]; setOn: (sound: CallSound, on: boolean) => void };
export const useCallSounds = create<Setting>()(
  persist(
    (set) => ({
      off: [],
      setOn: (sound, on) => {
        set(({ off }) => ({ off: on ? off.filter((item) => item !== sound) : [...off, sound] }));
        // Turning one on lets it be heard.
        if (on) playCallSound(sound);
      },
    }),
    { name: "call-sounds", storage: keptOnPhone<Pick<Setting, "off">>("phone"), partialize: ({ off }) => ({ off }) },
  ),
);

async function play(sound: CallSound) {
  const { localUri } = await Asset.fromModule(files[sound]).downloadAsync();
  if (localUri) await playInCall(localUri);
}

/** The same sounds as on a computer. A call goes on without one that can't be played. */
export function playCallSound(sound: CallSound) {
  if (!useCallSounds.getState().off.includes(sound)) play(sound).catch((error: unknown) => console.warn("A call sound couldn't be played", error));
}
