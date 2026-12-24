import { reasonOf } from "@/model/reason";
import { tellCall, usePhoneCall } from "@/model/call_store";
import { engine } from "./engine";

let asking = false;

/** Shares this phone's screen in the call, once the person has said so to the phone itself, or stops sharing it. */
export async function shareScreen() {
  const { controls } = usePhoneCall.getState();
  if (!controls || asking) return;
  if (controls.screenOn) return controls.toggleScreen();
  asking = true;
  try {
    const { room } = controls;
    if (!(await engine.screenAllowed())) return;
    // The call may have ended or changed while the person was asked.
    const now = usePhoneCall.getState().controls;
    if (now && now.room === room) now.toggleScreen({ audio: false, contentHint: "detail" });
  } catch (error) {
    tellCall({ message: reasonOf(error), tone: "error" });
  } finally {
    asking = false;
  }
}
