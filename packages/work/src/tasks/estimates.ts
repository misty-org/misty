import type { EstimateScale } from "./task_types";

const sizes = [
  { value: 1, label: "XS" },
  { value: 2, label: "S" },
  { value: 3, label: "M" },
  { value: 5, label: "L" },
  { value: 8, label: "XL" },
  { value: 13, label: "XXL" },
];

const scales: Record<Exclude<EstimateScale, "">, number[]> = {
  points: [1, 2, 3, 5, 8, 13],
  linear: [1, 2, 3, 4, 5, 6, 7],
  sizes: [1, 2, 3, 5, 8, 13],
};

export const estimateScales: { value: EstimateScale; label: string }[] = [
  { value: "", label: "Off" },
  { value: "points", label: "Points (1, 2, 3, 5, 8, 13)" },
  { value: "linear", label: "Points (1 to 7)" },
  { value: "sizes", label: "T-shirt sizes" },
];

export const estimateWord = (value: number, scale: EstimateScale | undefined) =>
  (scale === "sizes" ? sizes.find((size) => size.value === value)?.label : undefined) ??
  String(value);

/** The sizes a task can be given. */
export const estimateChoices = (scale: EstimateScale) =>
  scale ? scales[scale].map((value) => ({ value, label: estimateWord(value, scale) })) : [];

/** A task's size in words, on its own. */
export const estimateName = (value: number, scale: EstimateScale | undefined) =>
  scale === "sizes" ? estimateWord(value, scale) : value === 1 ? "1 point" : `${value} points`;
