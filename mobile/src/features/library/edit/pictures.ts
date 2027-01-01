import { launchImageLibraryAsync, UIImagePickerPreferredAssetRepresentationMode } from "expo-image-picker";
import { pathOf } from "../../../../modules/office";

/** One picture from the person's photos. iOS shows its own picker, so the app never sees the rest. */
export async function pickPicture() {
  const { canceled, assets } = await launchImageLibraryAsync({
    mediaTypes: ["images"],
    quality: 0.9,
    exif: false,
    preferredAssetRepresentationMode: UIImagePickerPreferredAssetRepresentationMode.Compatible,
  });
  const picked = assets?.[0];
  if (canceled || !picked) return undefined;
  return { picture: pathOf(picked.uri), mime: picked.mimeType ?? "image/jpeg", width: picked.width, height: picked.height };
}
