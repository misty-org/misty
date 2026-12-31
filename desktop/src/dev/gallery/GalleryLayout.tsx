import { cn, Separator, Surface, Text } from "@misty-ui/desktop";
import type { ReactNode } from "react";

export function GallerySection(props: { title: string; children: ReactNode }) {
  return (
    <section className="grid gap-4" aria-label={props.title}>
      <div className="grid gap-2">
        <Text as="h2" size="page" weight="semibold" tone="bright">
          {props.title}
        </Text>
        <Separator />
      </div>
      {props.children}
    </section>
  );
}

export function GalleryRow(props: { label: string; children: ReactNode }) {
  return (
    <div className="grid grid-cols-[10rem_minmax(0,1fr)] items-center gap-4">
      <Text size="meta" tone="muted">
        {props.label}
      </Text>
      <div className="flex min-w-0 items-center gap-2">{props.children}</div>
    </div>
  );
}

export function GalleryWidths(props: {
  label: string;
  widths: ReadonlyArray<number>;
  children: (width: number) => ReactNode;
}) {
  return (
    <div className="grid grid-cols-[10rem_minmax(0,1fr)] items-start gap-4">
      <Text size="meta" tone="muted" className="pt-1">
        {props.label}
      </Text>
      <div className="grid min-w-0 gap-4">
        {props.widths.map((width) => (
          <div key={width} className="grid min-w-0 max-w-full gap-1" style={{ width }}>
            <Text size="caption" tone="muted">
              {width}px
            </Text>
            <div className="min-w-0 overflow-hidden">{props.children(width)}</div>
            <Separator />
          </div>
        ))}
      </div>
    </div>
  );
}

export function GalleryMatrix(props: {
  columns: ReadonlyArray<string>;
  rows: ReadonlyArray<{ label: string; cells: ReadonlyArray<ReactNode> }>;
}) {
  return (
    <div
      className="grid items-center gap-x-4 gap-y-3"
      style={{
        gridTemplateColumns: `calc(var(--spacing) * 40) repeat(${props.columns.length}, max-content)`,
      }}
    >
      <span />
      {props.columns.map((column) => (
        <Text key={column} size="caption" tone="muted">
          {column}
        </Text>
      ))}
      {props.rows.map((row) => (
        <div key={row.label} className="contents">
          <Text size="meta" tone="muted">
            {row.label}
          </Text>
          {row.cells.map((cell, index) => (
            <div key={`${row.label}-${props.columns[index]}`} className="flex items-center gap-2">
              {cell}
            </div>
          ))}
        </div>
      ))}
    </div>
  );
}

export function GalleryStage(props: { className?: string; children: ReactNode }) {
  return (
    <Surface tone="media" radius="md" className={cn("relative overflow-hidden", props.className)}>
      {props.children}
    </Surface>
  );
}

export function GalleryPane(props: { children: ReactNode }) {
  return (
    <div className="grid w-full max-w-md gap-1">
      <div className="h-56">{props.children}</div>
      <Separator />
    </div>
  );
}
