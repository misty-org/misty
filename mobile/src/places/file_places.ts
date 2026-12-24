import { useEffect, useMemo } from "react";
import { useAccount } from "@/model/account_store";
import { useDeviceTrust } from "@/model/device_trust_store";
import { useStore } from "@/model/store";
import { computerSource, type Computer, type ComputerSource } from "./computer_source";
import { useFiles } from "./files_store";
import { usePhonePlaces } from "./phone";
import { computerPlaceId, type FilePlace, type FileSource } from "./source";
import { loadStorage, storagePlace, storageSource, useStorage } from "./storage_accounts";
import { fileTransferCarrier } from "./transfer_carrier";

const COMPUTER_PLATFORMS = new Set(["macos", "windows", "linux"]);

// Computers are kept once, so a file that is open knows what it was when its contents were brought.
const sources = new Map<string, ComputerSource>();

function ensureSource(computer: Computer): ComputerSource {
  const existing = sources.get(computer.id);
  if (existing) {
    existing.computer.name = computer.name;
    return existing;
  }
  const created = computerSource(computer, fileTransferCarrier);
  sources.set(computer.id, created);
  return created;
}

/** Forgets what the computers said, such as their folders and what was opened from them. */
export const forgetSources = () => {
  sources.forEach((source) => source.forget());
  sources.clear();
};

/** Every place Files opens: the person's computers, their storage accounts, then what is on this phone. */
export function useFilePlaces() {
  const phone = usePhonePlaces();
  const accounts = useStorage((state) => state.accounts);
  useEffect(() => {
    if (!useStorage.getState().accounts) void loadStorage().catch(() => undefined);
  }, []);
  const { places: onPhone, sourceOf: phoneSource, askForPhotos, choosePhotos } = phone;
  const account = useAccount((state) => state.account);
  const accountComputers = useAccount((state) => state.computers);
  const trustedDevices = useDeviceTrust((state) => state.devices);
  const trustLoaded = useDeviceTrust((state) => state.loaded);
  const storeComputers = useStore((state) => state.computers);

  useEffect(() => {
    if (account && !trustLoaded) {
      void useDeviceTrust.getState().load().catch(() => undefined);
    }
  }, [account, trustLoaded]);

  const computers = useMemo<Computer[]>(() => {
    const fromTrust = trustedDevices
      .filter((device) => COMPUTER_PLATFORMS.has(device.platform) && !device.revoked_at)
      .map((device): Computer => ({ id: device.device_id, name: device.name || device.device_id }));
    if (fromTrust.length > 0) return fromTrust;
    if (storeComputers.length > 0) {
      return storeComputers.map(({ id, name }) => ({ id, name }));
    }
    return (accountComputers ?? []).map(({ id, name }) => ({ id, name }));
  }, [accountComputers, storeComputers, trustedDevices]);

  const computerPlaces = useMemo<FilePlace[]>(() => {
    const activeIds = new Set(computers.map((item) => item.id));
    for (const [id, source] of sources) {
      if (!activeIds.has(id)) {
        source.forget();
        sources.delete(id);
      }
    }
    return computers.map((computer) => {
      ensureSource(computer);
      return {
        id: computerPlaceId(computer.id),
        kind: "computer",
        name: computer.name,
        root: "",
        computerId: computer.id,
      };
    });
  }, [computers]);

  return useMemo(
    () => ({
      ...phone,
      // Other photos can be seen afterwards, so what shows them reads again.
      askForPhotos: () => askForPhotos().finally(() => useFiles.getState().changed("photos")),
      choosePhotos: () => choosePhotos().finally(() => useFiles.getState().changed("photos")),
      places: [...computerPlaces, ...(accounts ?? []).map(storagePlace), ...onPhone],
      sourceOf: (place: FilePlace): FileSource =>
        (place.computerId && sources.get(place.computerId)) || storageSource(place) || phoneSource(place),
    }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [accounts, computerPlaces, onPhone, phone.photos],
  );
}

/** One place by its ID, and what can be done in it. Nothing when it was taken away. */
export function usePlaceAt(id: string) {
  const { places, sourceOf } = useFilePlaces();
  const place = places.find((item) => item.id === id);
  const source = useMemo(
    () => place && sourceOf(place),
    // The same place keeps its source, so its pages don't read again whenever the list is made anew.
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [place?.id, place?.root],
  );
  return place && source ? { place, source } : undefined;
}
