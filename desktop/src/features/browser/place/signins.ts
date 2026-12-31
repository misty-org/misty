import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useEffect, useState } from "react";
import { notify } from "@misty-ui/desktop";
import { hasTauriInternals } from "@/shared/platform/tauri";
import { personStore } from "./browserTabs";

export interface SignIn {
  site: string;
  allowed: boolean;
}

/** The sites the person is signed in to in the Browser, and the ones their agents may use. */
export function useSignIns() {
  const [sites, setSites] = useState<SignIn[] | null>(null);
  const store = personStore();
  useEffect(() => {
    if (!hasTauriInternals() || !store) return setSites([]);
    let current = true;
    const load = () =>
      void invoke<SignIn[]>("browser_signins", { store }).then(
        (found) => current && setSites(found),
        () => current && setSites([]),
      );
    load();
    const stop = listen("misty://browser-signins", load);
    return () => {
      current = false;
      void stop.then((end) => end()).catch(() => undefined);
    };
  }, [store]);
  const allow = (site: string, allowed: boolean) => {
    const before = sites;
    setSites(
      (list) => list?.map((item) => (item.site === site ? { site, allowed } : item)) ?? list,
    );
    void invoke("browser_signin_allow", { store, site, allowed }).catch(() => {
      setSites(before);
      notify({ message: `That couldn't change for ${site}. Try again.`, tone: "error" });
    });
  };
  return { sites, allow };
}
