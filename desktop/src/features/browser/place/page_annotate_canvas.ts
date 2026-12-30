export type DrawTool = "pen" | "box" | "arrow" | "text";

export interface ToneChoice {
  id: "red" | "amber" | "blue" | "green" | "violet";
  label: string;
  cssVar: string;
}

export const TONE_CHOICES: readonly ToneChoice[] = [
  { id: "red", label: "Red", cssVar: "--color-tone-red" },
  { id: "amber", label: "Amber", cssVar: "--color-tone-amber" },
  { id: "blue", label: "Blue", cssVar: "--color-tone-blue" },
  { id: "green", label: "Green", cssVar: "--color-tone-green" },
  { id: "violet", label: "Violet", cssVar: "--color-tone-violet" },
];

export interface Point {
  x: number;
  y: number;
}

export type AnnotationShape =
  | { kind: "pen"; colorVar: string; points: Point[] }
  | { kind: "box"; colorVar: string; start: Point; end: Point }
  | { kind: "arrow"; colorVar: string; start: Point; end: Point }
  | { kind: "text"; colorVar: string; at: Point; text: string };

function resolveCssColor(cssVar: string): string {
  if (typeof document === "undefined") return "rgb(0, 0, 0)";
  const probe = document.createElement("span");
  probe.style.color = `var(${cssVar})`;
  probe.style.display = "none";
  document.body.appendChild(probe);
  const resolved = getComputedStyle(probe).color;
  probe.remove();
  return resolved || "rgb(0, 0, 0)";
}

export function resolveAnnotationPalette(): Record<string, string> {
  const vars = [
    ...TONE_CHOICES.map((choice) => choice.cssVar),
    "--color-charcoal-card",
    "--color-cream-bright",
  ];
  return Object.fromEntries(vars.map((name) => [name, resolveCssColor(name)]));
}

export function drawAnnotationShape(
  ctx: CanvasRenderingContext2D,
  shape: AnnotationShape,
  scaleFactor: number,
  palette: Record<string, string>,
) {
  const color = palette[shape.colorVar] ?? resolveCssColor(shape.colorVar);
  const lineWidth = Math.max(2.5, 3.2 * scaleFactor);
  ctx.save();
  ctx.strokeStyle = color;
  ctx.fillStyle = color;
  ctx.lineWidth = lineWidth;
  ctx.lineCap = "round";
  ctx.lineJoin = "round";

  if (shape.kind === "pen") {
    if (!shape.points.length) {
      ctx.restore();
      return;
    }
    ctx.beginPath();
    ctx.moveTo(shape.points[0]!.x, shape.points[0]!.y);
    for (let i = 1; i < shape.points.length; i += 1) {
      const prev = shape.points[i - 1]!;
      const curr = shape.points[i]!;
      ctx.quadraticCurveTo(prev.x, prev.y, (prev.x + curr.x) / 2, (prev.y + curr.y) / 2);
    }
    const last = shape.points.at(-1)!;
    ctx.lineTo(last.x, last.y);
    ctx.stroke();
  } else if (shape.kind === "box") {
    const x = Math.min(shape.start.x, shape.end.x);
    const y = Math.min(shape.start.y, shape.end.y);
    const width = Math.abs(shape.end.x - shape.start.x);
    const height = Math.abs(shape.end.y - shape.start.y);
    ctx.save();
    ctx.globalAlpha = 0.16;
    ctx.fillRect(x, y, width, height);
    ctx.restore();
    ctx.strokeRect(x, y, width, height);
  } else if (shape.kind === "arrow") {
    const { start, end } = shape;
    ctx.beginPath();
    ctx.moveTo(start.x, start.y);
    ctx.lineTo(end.x, end.y);
    ctx.stroke();
    const angle = Math.atan2(end.y - start.y, end.x - start.x);
    const head = Math.max(12, 14 * scaleFactor);
    ctx.beginPath();
    ctx.moveTo(end.x, end.y);
    ctx.lineTo(
      end.x - head * Math.cos(angle - Math.PI / 6),
      end.y - head * Math.sin(angle - Math.PI / 6),
    );
    ctx.lineTo(
      end.x - head * Math.cos(angle + Math.PI / 6),
      end.y - head * Math.sin(angle + Math.PI / 6),
    );
    ctx.closePath();
    ctx.fill();
  } else if (shape.kind === "text") {
    const fontSize = Math.round(16 * scaleFactor);
    ctx.font = `600 ${fontSize}px -apple-system, BlinkMacSystemFont, "Segoe UI", sans-serif`;
    const padX = 10 * scaleFactor;
    const padY = 6 * scaleFactor;
    const metrics = ctx.measureText(shape.text);
    const boxWidth = metrics.width + padX * 2;
    const boxHeight = fontSize + padY * 2;
    const x = shape.at.x;
    const y = Math.max(0, shape.at.y - boxHeight / 2);
    const bg = palette["--color-charcoal-card"] ?? color;
    const fg = palette["--color-cream-bright"] ?? color;
    ctx.fillStyle = bg;
    ctx.beginPath();
    ctx.roundRect(x, y, boxWidth, boxHeight, 6 * scaleFactor);
    ctx.fill();
    ctx.strokeStyle = color;
    ctx.lineWidth = Math.max(1.5, 2 * scaleFactor);
    ctx.stroke();
    ctx.fillStyle = fg;
    ctx.textBaseline = "middle";
    ctx.fillText(shape.text, x + padX, y + boxHeight / 2);
  }

  ctx.restore();
}
