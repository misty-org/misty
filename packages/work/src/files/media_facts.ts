/** What a picture, video or song says about itself. */
export interface MediaFacts {
  width?: number;
  height?: number;
  takenAt?: number;
  camera?: string;
  durationMs?: number;
  format?: string;
  lens?: string;
  iso?: number;
  aperture?: number;
  exposure?: string;
  focalLength?: number;
  latitude?: number;
  longitude?: number;
  codec?: string;
  bitrateKbps?: number;
  sampleRate?: number;
  channels?: number;
  artist?: string;
  album?: string;
  title?: string;
  genre?: string;
  year?: number;
}

export interface MapPoint {
  latitude: number;
  longitude: number;
}

/** One line of a file's facts. `place` when it is somewhere on a map. */
export interface MediaFact {
  label: string;
  value: string;
  place?: MapPoint;
}

export const mapLink = ({ latitude, longitude }: MapPoint) =>
  `https://www.google.com/maps/search/?api=1&query=${latitude},${longitude}`;

export function lengthOf(ms: number) {
  const seconds = Math.round(ms / 1000);
  const hours = Math.floor(seconds / 3600);
  const minutes = Math.floor((seconds % 3600) / 60);
  const rest = String(seconds % 60).padStart(2, "0");
  return hours ? `${hours}:${String(minutes).padStart(2, "0")}:${rest}` : `${minutes}:${rest}`;
}

/** `known` when the dimensions are shown already. */
export function mediaFacts(
  media: MediaFacts | null | undefined,
  known: boolean,
  dateText: (at: number) => string,
): MediaFact[] {
  if (!media) return [];
  const rows: MediaFact[] = [];
  const add = (label: string, value: string | undefined) => {
    if (value) rows.push({ label, value });
  };
  const all = (parts: (string | undefined)[]) => parts.filter(Boolean).join(", ");
  add("Taken", media.takenAt ? dateText(media.takenAt) : undefined);
  add("Camera", media.camera);
  add("Lens", media.lens);
  add(
    "Exposure",
    all([
      media.aperture ? `ƒ/${media.aperture.toFixed(1)}` : "",
      media.exposure,
      media.iso ? `ISO ${media.iso}` : "",
      media.focalLength ? `${Math.round(media.focalLength)} mm` : "",
    ]),
  );
  const { latitude, longitude } = media;
  if (latitude !== undefined && longitude !== undefined)
    rows.push({
      label: "Location",
      value: `${latitude.toFixed(5)}, ${longitude.toFixed(5)}`,
      place: { latitude, longitude },
    });
  if (!known && media.width && media.height) add("Dimensions", `${media.width} × ${media.height}`);
  add("Length", media.durationMs ? lengthOf(media.durationMs) : undefined);
  add("Title", media.title);
  add("Artist", media.artist);
  add("Album", media.album);
  add("Genre", media.genre);
  add("Year", media.year ? String(media.year) : undefined);
  add(
    "Encoding",
    all([
      media.codec,
      media.bitrateKbps ? `${media.bitrateKbps} kb/s` : "",
      media.sampleRate ? `${(media.sampleRate / 1000).toFixed(1)} kHz` : "",
      media.channels === 1 ? "mono" : media.channels === 2 ? "stereo" : "",
    ]),
  );
  add("Format", media.format);
  return rows;
}
