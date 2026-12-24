export interface MapSpot {
  id: string;
  latitude: number;
  longitude: number;
}

export interface MapLook {
  dark: boolean;
  /** The app's own colors, by CSS variable. */
  colors: Record<string, string>;
}

/** What the page tells the app. It knows where photos were taken, and nothing else about them. */
export type MapTold =
  | { type: "ready" }
  | { type: "opened" }
  | { type: "failed" }
  /** The photos under a pin or a group of pins, by their IDs. */
  | { type: "chosen"; ids: string[] }
  /** The credit of the map service was pressed. */
  | { type: "link"; url: string };

export interface MapPage {
  /** Draws the map, or draws it again in another look. */
  open(look: MapLook): void;
  show(spots: MapSpot[]): void;
}
