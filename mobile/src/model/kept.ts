import { Directory, File } from "expo-file-system";
import { createJSONStorage } from "zustand/middleware";
import { privateFolder } from "@/places/phone/private_data";
import { accountFile, isKeeping } from "./account_folder";

const phoneFile = (name: string) => new File(new Directory(privateFolder, "kept"), `${name}.json`);

/**
 * Keeps a store's plain values in the app's private folder, so they are still there after a restart. They are the open
 * account's, and out of sight in any other one, unless they are about the `phone` itself.
 */
export const keptOnPhone = <State>(whose: "account" | "phone" = "account") => {
  const fileOf = whose === "phone" ? phoneFile : accountFile;
  return createJSONStorage<State>(() => ({
    getItem: (name) => {
      const file = fileOf(name);
      return file.exists ? file.textSync() : null;
    },
    setItem: (name, value) => {
      if (whose === "account" && !isKeeping()) return;
      const file = fileOf(name);
      file.parentDirectory.create({ intermediates: true, idempotent: true });
      file.writeSync(value);
    },
    removeItem: (name) => {
      const file = fileOf(name);
      if (file.exists) file.delete();
    },
  }));
};
