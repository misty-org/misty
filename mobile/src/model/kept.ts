import { Directory, File } from "expo-file-system";
import { createJSONStorage } from "zustand/middleware";
import { privateFolder } from "@/places/phone/private_data";

const fileOf = (name: string) => new File(privateFolder, "kept", `${name}.json`);

/** Keeps a store's plain values in the app's private folder, so they are still there after a restart. */
export const keptOnPhone = <State>() =>
  createJSONStorage<State>(() => ({
    getItem: (name) => {
      const file = fileOf(name);
      return file.exists ? file.textSync() : null;
    },
    setItem: (name, value) => {
      new Directory(privateFolder, "kept").create({ intermediates: true, idempotent: true });
      fileOf(name).write(value);
    },
    removeItem: (name) => {
      const file = fileOf(name);
      if (file.exists) file.delete();
    },
  }));
