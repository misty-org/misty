import { Linking } from "react-native";

/** Opens a web address that came from a Bot or a website. Nothing else is followed. */
export async function openWebLink(url: string): Promise<void> {
  if (!/^https?:\/\//i.test(url)) throw new Error("That link isn’t a web address.");
  await Linking.openURL(url).catch(() => {
    throw new Error("Nothing on this phone opens that link.");
  });
}
