import { create } from "zustand";
import {
  onFilesEvent,
  signInFailedEvent,
  sourcesAPI,
  type SignInFailed,
} from "@/features/file-access";
import type { StorageService } from "./storage_services";

/** Settings starts a sign-in from one service's section, and Files from Add location. */
type StartedIn = "files" | "settings";

export interface SignIn {
  service: StorageService;
  name: string;
  root: string;
  contents: boolean;
}

export interface FailedSignIn extends SignIn {
  startedIn: StartedIn;
  error: string;
}

const useFailedSignIns = create<{ failed: FailedSignIn | null }>(() => ({ failed: null }));

export const forgetFailedSignIn = () => useFailedSignIns.setState({ failed: null });

let waiting: (SignIn & { startedIn: StartedIn }) | null = null;
let following = false;

/**
 * Answers with the page to open in the browser. What goes wrong there is kept until the place the
 * sign-in was started from shows it, since the person is in another app by then.
 */
export async function startSignIn(signIn: SignIn, startedIn: StartedIn): Promise<string> {
  if (!following) {
    following = true;
    onFilesEvent<SignInFailed>(signInFailedEvent, ({ service, error }) => {
      if (waiting?.service !== service) return;
      useFailedSignIns.setState({ failed: { ...waiting, error } });
      waiting = null;
    });
  }
  waiting = null;
  const page = await sourcesAPI.cloudSignIn(signIn);
  forgetFailedSignIn();
  waiting = { ...signIn, startedIn };
  return page;
}

export function useFailedSignIn(startedIn: StartedIn, service?: StorageService) {
  const failed = useFailedSignIns((state) => state.failed);
  if (failed?.startedIn !== startedIn || (service && failed.service !== service)) return null;
  return failed;
}
