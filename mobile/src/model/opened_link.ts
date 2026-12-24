import { File } from "expo-file-system";
import { Linking } from "react-native";
import { create } from "zustand";
import { privateFolder } from "@/places/phone/private_data";

/** The link Misty was opened with. It waits here while someone still signs in or sets up. */
export const useOpenedLink = create<{ url?: string }>(() => ({}));
const take = (url?: string | null) => {
  // Google's sign-in hears its own.
  if (url && !/:\/\/auth\//i.test(url)) useOpenedLink.setState({ url });
};

// The phone names the link that launched Misty again each time the app starts anew inside, as when another account
// opens. What was still waiting then is written down, so a link is followed once and none is lost.
const left = new File(privateFolder, "opened-link.json");
function takeLeft(): { url: string | null } | undefined {
  try {
    if (!left.exists) return undefined;
    const { url } = JSON.parse(left.textSync()) as { url?: unknown };
    left.delete();
    return { url: typeof url === "string" ? url : null };
  } catch {
    return { url: null };
  }
}

/** Called right before Misty starts anew. */
export function keepOpenedLink() {
  privateFolder.create({ intermediates: true, idempotent: true });
  left.writeSync(JSON.stringify({ url: useOpenedLink.getState().url }));
}

Linking.addEventListener("url", ({ url }) => take(url));
const kept = takeLeft();
if (kept) take(kept.url);
else void Linking.getInitialURL().then(take, () => undefined);
