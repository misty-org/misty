import type { Swatch } from "@misty/ui-native";

// These go in people's files, so they are the files' own colors and not the app's.

/** For words, and for lines around shapes. */
export const inks: readonly Swatch[] = [
  { name: "Automatic" },
  { name: "Black", color: "#000000" },
  { name: "Dark gray", color: "#434343" },
  { name: "Gray", color: "#999999" },
  { name: "White", color: "#ffffff" },
  { name: "Dark red", color: "#980000" },
  { name: "Red", color: "#d93025" },
  { name: "Orange", color: "#e8710a" },
  { name: "Yellow", color: "#f9ab00" },
  { name: "Green", color: "#188038" },
  { name: "Teal", color: "#12838f" },
  { name: "Blue", color: "#1a73e8" },
  { name: "Dark blue", color: "#174ea6" },
  { name: "Purple", color: "#8430ce" },
  { name: "Pink", color: "#c2185b" },
];

/** For what is behind words: a cell or a shape. */
export const fills: readonly Swatch[] = [
  { name: "None" },
  { name: "White", color: "#ffffff" },
  { name: "Light gray", color: "#efefef" },
  { name: "Gray", color: "#b7b7b7" },
  { name: "Dark gray", color: "#434343" },
  { name: "Light red", color: "#f4cccc" },
  { name: "Light orange", color: "#fce5cd" },
  { name: "Light yellow", color: "#fff2cc" },
  { name: "Light green", color: "#d9ead3" },
  { name: "Light teal", color: "#d0e0e3" },
  { name: "Light blue", color: "#cfe2f3" },
  { name: "Light purple", color: "#d9d2e9" },
  { name: "Red", color: "#d93025" },
  { name: "Orange", color: "#e8710a" },
  { name: "Green", color: "#188038" },
  { name: "Blue", color: "#1a73e8" },
  { name: "Purple", color: "#8430ce" },
];

/** The only highlights a Word file can hold, by the names it gives them. */
export const highlights = [
  { name: "None", id: "none" },
  { name: "Yellow", color: "#ffff00", id: "yellow" },
  { name: "Bright green", color: "#00ff00", id: "green" },
  { name: "Turquoise", color: "#00ffff", id: "cyan" },
  { name: "Pink", color: "#ff00ff", id: "magenta" },
  { name: "Red", color: "#ff0000", id: "red" },
  { name: "Dark yellow", color: "#808000", id: "darkYellow" },
  { name: "Green", color: "#008000", id: "darkGreen" },
  { name: "Teal", color: "#008080", id: "darkCyan" },
  { name: "Light gray", color: "#c0c0c0", id: "lightGray" },
] as const;
