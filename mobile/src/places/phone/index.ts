import type * as Library from "expo-media-library";
import { requireOptionalNativeModule } from "expo";
import { useCallback, useEffect, useMemo } from "react";
import { Linking, PermissionsAndroid } from "react-native";
import { create } from "zustand";
import { FilesProblem, type FilePlace, type FileSource } from "@/places/source";
import { folders as native } from "../../../modules/folders";
import { folderSource } from "./folder_source";
import { accessFrom, photoSource, type PhotoAccess } from "./photo_source";
import { root } from "./paths";
import { explained } from "./problems";
import { onAndroid } from "@/shell/this_phone";

/** Nothing in an app that was built before it. */
const library: typeof Library | undefined = requireOptionalNativeModule("ExpoMediaLibraryNext")
  ? // An import would run in every app, and the package stops one that was built without its native part from starting.
    // eslint-disable-next-line @typescript-eslint/no-require-imports
    require("expo-media-library")
  : undefined;

type State = { picked: FilePlace[]; photos: PhotoAccess };
const usePlaces = create<State>(() => ({ picked: [], photos: "unasked" }));

const misty: FilePlace = { id: "misty", kind: "misty", name: "Misty", root };
const photosPlace: FilePlace = { id: "photos", kind: "photos", name: "Photos", root };
const pickedId = "picked:";

const photoAccess = async () => {
  const photos = library ? accessFrom(await library.getPermissionsAsync()) : "unasked";
  if (photos !== usePlaces.getState().photos) usePlaces.setState({ photos });
  return photos;
};

let isPickedKnown = false;
/** Whether the folders from other apps are known yet, so one that isn't among the places was taken out of Files. */
export const pickedKnown = () => isPickedKnown;

async function loadPicked() {
  if (!native) return;
  const picked = (await native.folders()).map(({ id, name }): FilePlace => ({ id: pickedId + id, kind: "picked", name, root }));
  isPickedKnown = true;
  usePlaces.setState({ picked });
}

const sources = new Map<string, FileSource>();
function sourceOf(place: FilePlace): FileSource {
  const known = sources.get(place.id);
  if (known) return known;
  let source: FileSource | undefined;
  if (native && place.kind === "misty") source = folderSource(native, "misty", place.name);
  if (native && place.kind === "picked") source = folderSource(native, place.id.slice(pickedId.length), place.name);
  if (native && library && place.kind === "photos") source = photoSource(library, native, photoAccess);
  if (!source) throw tooOld();
  sources.set(place.id, source);
  return source;
}

/** Misty's own folder on this phone, or nothing in an app that was built without it. */
export const mistyFolder = () => (native ? { place: misty, source: sourceOf(misty) } : undefined);

const tooOld = () => new FilesProblem("app_old", "This version of Misty can't do this yet. Update Misty, then try again.");

/** Lets a person add a folder from another app. Adding one again also mends one that stopped opening. */
async function pickFolder() {
  if (!native) throw tooOld();
  await explained(native.pick(), "this folder");
  await loadPicked();
}

async function forget(place: FilePlace) {
  if (!native || place.kind !== "picked") return;
  await explained(native.forget(place.id.slice(pickedId.length)), place.name);
  sources.delete(place.id);
  await loadPicked();
}

/** iOS asks only once. After a no, only its Settings can change it. */
async function askForPhotos() {
  if (!library) throw tooOld();
  if ((await photoAccess()) === "denied") return Linking.openSettings();
  await library.requestPermissionsAsync();
  await photoAccess();
}

/** Ends when the person is done choosing, so what is shown can be listed again. */
async function choosePhotos() {
  if (!native || !library) throw tooOld();
  if (onAndroid) {
    // Asking again is how Android shows its picker once only some were allowed.
    const { READ_MEDIA_IMAGES, READ_MEDIA_VIDEO, READ_MEDIA_VISUAL_USER_SELECTED } = PermissionsAndroid.PERMISSIONS;
    await PermissionsAndroid.requestMultiple([READ_MEDIA_IMAGES!, READ_MEDIA_VIDEO!, READ_MEDIA_VISUAL_USER_SELECTED!]);
  } else await explained(native.choosePhotos(), "Photos");
  await photoAccess();
}

/** The places in Files that are on this phone. One that this app was built without isn't there. */
export function usePhonePlaces() {
  const { picked, photos } = usePlaces();
  useEffect(() => {
    void loadPicked().catch(() => {});
    void photoAccess().catch(() => {});
  }, []);
  const places = useMemo(() => [...(native ? [misty, ...picked] : []), ...(native && library ? [photosPlace] : [])], [picked]);
  return { places, sourceOf: useCallback(sourceOf, []), addFolder: pickFolder, forget, photos, askForPhotos, choosePhotos };
}
