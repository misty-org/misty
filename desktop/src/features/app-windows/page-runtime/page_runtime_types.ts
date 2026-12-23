export interface BrowserBounds {
  x: number;
  y: number;
  width: number;
  height: number;
  cornerRadii?: [number, number, number, number];
  presentation?: {
    zoom: number;
    viewport?: [number, number];
    appearance: BrowserTheme;
  };
}

export type BrowserTheme = "dark" | "light" | "system";
