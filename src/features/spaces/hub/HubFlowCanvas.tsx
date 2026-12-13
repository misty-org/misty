import { useEffect, useMemo, useRef, useState, type ReactElement, type ReactNode } from "react";
import { Plus } from "lucide-react";
import {
  Button,
  Pressable,
  StateMark,
  Surface,
  Text,
  useTouch,
} from "@misty/ui";
import type { SpaceConversation } from "@/features/spaces";
import {
  deviceDisplayLabel,
  resolveChannelDevice,
  type ChannelDevicesResult,
} from "@/features/agents";
import type { HubAppearance, HubShape } from "./hub_api";
import { hueShiftByColor, spriteByShape, type HubLayerId } from "./hub_sprites";
import blob2d from "./assets/core_2d_blob.png";
import squircle2d from "./assets/core_2d_squircle.png";
import cone2d from "./assets/core_2d_cone.png";
import orb2d from "./assets/core_2d_orb.png";
import brainIcon from "./assets/core_icon_brain.png";
import voiceIcon from "./assets/core_icon_voice.png";
import memoryIcon from "./assets/core_icon_memory.png";
import skillsIcon from "./assets/core_icon_skills.png";

const buddySprites = [blob2d, squircle2d, cone2d, orb2d];

interface FlowCurve {
  id: string;
  d: string;
  active: boolean;
  hovered: boolean;
}

function cubicPath(x1: number, y1: number, x2: number, y2: number): string {
  const dx = Math.abs(x2 - x1) * 0.48;
  return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
}

export function HubFlowCanvas({
  appearance,
  name,
  enabled,
  enabling,
  onTurnOn,
  llmLabel,
  voiceLabel,
  memoryCount,
  skillCount,
  agentChannels,
  devicesByChannel,
  activeChannelIds,
  openLayer,
  renderLayerPopover,
  onOpenChannel,
  onCreateChannel,
}: {
  appearance: HubAppearance;
  name: string;
  enabled: boolean;
  enabling: boolean;
  onTurnOn: () => void;
  llmLabel: string;
  voiceLabel: string;
  memoryCount: number;
  skillCount: number;
  agentChannels: SpaceConversation[];
  devicesByChannel: Record<string, ChannelDevicesResult | undefined>;
  activeChannelIds: ReadonlySet<string>;
  openLayer: HubLayerId | null;
  renderLayerPopover: (
    layer: HubLayerId,
    trigger: ReactElement,
    placement?: { side?: "top" | "right" | "bottom" | "left"; align?: "start" | "center" | "end" },
  ) => ReactNode;
  onOpenChannel: (channelId: string) => void;
  onCreateChannel?: () => void;
}) {
  const touch = useTouch();
  const stageRef = useRef<HTMLDivElement | null>(null);
  const centerRef = useRef<HTMLDivElement | null>(null);
  const leftRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const rightRefs = useRef<Record<string, HTMLDivElement | null>>({});
  const heroImgRef = useRef<HTMLImageElement | null>(null);

  const [stageSize, setStageSize] = useState({ width: 960, height: 520 });
  const [curves, setCurves] = useState<FlowCurve[]>([]);
  const [hoveredId, setHoveredId] = useState<string | null>(null);

  const compact = touch || stageSize.width < 680;
  const visibleChannels = useMemo(() => agentChannels.slice(0, 6), [agentChannels]);

  const shape: HubShape = appearance.shape ?? "cloud";
  const heroSrc = spriteByShape[shape];
  const tintClass = shape === "cloud" ? (hueShiftByColor[appearance.color] ?? "") : "";

  const capabilities = useMemo(
    () => [
      { id: "brain" as const, label: "Brain", detail: llmLabel, src: brainIcon },
      { id: "voice" as const, label: "Voice", detail: voiceLabel, src: voiceIcon },
      {
        id: "memory" as const,
        label: "Memory",
        detail: memoryCount === 0 ? "None saved" : `${memoryCount} saved`,
        src: memoryIcon,
      },
      { id: "skills" as const, label: "Skills", detail: `${skillCount} active`, src: skillsIcon },
    ],
    [llmLabel, voiceLabel, memoryCount, skillCount],
  );

  // Smooth, GPU-only gentle float for Core's hero sprite (respects reduced motion).
  useEffect(() => {
    if (
      typeof window !== "undefined" &&
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches
    ) {
      return;
    }
    let raf = 0;
    const start = performance.now();
    const tick = (now: number) => {
      const t = (now - start) / 1000;
      const y = Math.sin(t * 1.6) * 5;
      const scale = 1 + Math.sin(t * 1.6 - 0.6) * 0.014;
      if (heroImgRef.current) {
        heroImgRef.current.style.transform = `translate3d(0, ${y.toFixed(2)}px, 0) scale(${scale.toFixed(4)})`;
      }
      raf = requestAnimationFrame(tick);
    };
    raf = requestAnimationFrame(tick);
    return () => cancelAnimationFrame(raf);
  }, []);

  // Measure node positions to draw exact bezier curves on desktop.
  useEffect(() => {
    const el = stageRef.current;
    if (!el) return;

    const recompute = () => {
      const box = el.getBoundingClientRect();
      if (box.width <= 0 || box.height <= 0) return;
      setStageSize({ width: box.width, height: box.height });

      if (touch || box.width < 680) {
        setCurves([]);
        return;
      }

      const centerEl = centerRef.current;
      if (!centerEl) return;
      const cRect = centerEl.getBoundingClientRect();
      const cLeftX = cRect.left - box.left;
      const cRightX = cRect.right - box.left;
      const cMidY = cRect.top - box.top + cRect.height / 2;

      const next: FlowCurve[] = [];

      for (const cap of capabilities) {
        const node = leftRefs.current[cap.id];
        if (!node) continue;
        const r = node.getBoundingClientRect();
        const x1 = r.right - box.left;
        const y1 = r.top - box.top + r.height / 2;
        next.push({
          id: `left:${cap.id}`,
          d: cubicPath(x1, y1, cLeftX, cMidY),
          active: false,
          hovered: hoveredId === cap.id,
        });
      }

      for (const ch of visibleChannels) {
        const node = rightRefs.current[ch.id];
        if (!node) continue;
        const r = node.getBoundingClientRect();
        const x2 = r.left - box.left;
        const y2 = r.top - box.top + r.height / 2;
        next.push({
          id: `right:${ch.id}`,
          d: cubicPath(cRightX, cMidY, x2, y2),
          active: activeChannelIds.has(ch.id),
          hovered: hoveredId === ch.id,
        });
      }

      setCurves(next);
    };

    recompute();
    const ro = new ResizeObserver(recompute);
    ro.observe(el);
    return () => ro.disconnect();
  }, [touch, capabilities, visibleChannels, activeChannelIds, hoveredId]);

  const dotGridStyle = {
    backgroundImage:
      "radial-gradient(color-mix(in srgb, var(--misty-theme-text-muted) 18%, transparent) 1px, transparent 1px)",
    backgroundSize: "24px 24px",
  };

  const renderChannelCard = (channel: SpaceConversation, index: number) => {
    const devRes = devicesByChannel[channel.id];
    const decision = devRes ? resolveChannelDevice(devRes) : null;
    const isRunning = activeChannelIds.has(channel.id);
    const hostLine = isRunning
      ? decision?.status === "selected"
        ? `Running on ${deviceDisplayLabel(decision.device)}`
        : "Running"
      : decision?.status === "selected"
        ? `Ready on ${deviceDisplayLabel(decision.device)}`
        : decision?.status === "needs_device"
          ? `${decision.readyDevices.length} ready devices`
          : devRes
            ? "No device ready"
            : "Agent channel";

    const markKind = isRunning
      ? ("working" as const)
      : decision?.status === "selected"
        ? ("done" as const)
        : ("waiting" as const);

    const sprite = buddySprites[index % buddySprites.length]!;

    return (
      <div
        key={channel.id}
        ref={(node) => {
          rightRefs.current[channel.id] = node;
        }}
        onMouseEnter={() => setHoveredId(channel.id)}
        onMouseLeave={() => setHoveredId((prev) => (prev === channel.id ? null : prev))}
      >
        <Pressable
          wash="control"
          onClick={() => onOpenChannel(channel.id)}
          className="w-full rounded-xl"
        >
          <Surface
            tone="card"
            edge="hairline"
            radius="xl"
            className="flex items-center gap-3 px-3 py-2.5 text-left"
          >
            <img
              src={sprite}
              alt=""
              aria-hidden="true"
              draggable={false}
              className="h-9 w-9 shrink-0 object-contain"
            />
            <div className="flex min-w-0 flex-1 flex-col gap-0.5">
              <div className="flex items-center justify-between gap-2">
                <Text size="control" tone="bright" weight="medium">
                  #{channel.title}
                </Text>
                <StateMark kind={markKind} label={hostLine} />
              </div>
              <Text size="caption" tone="muted">
                {hostLine}
              </Text>
            </div>
          </Surface>
        </Pressable>
      </div>
    );
  };

  if (compact) {
    // Mobile / narrow layout: vertical top -> middle -> bottom flow.
    return (
      <div
        ref={stageRef}
        style={dotGridStyle}
        className="relative flex w-full flex-col items-center gap-5 px-4 py-6"
      >
        {/* Top: Floating Core hero */}
        <div className="relative flex flex-col items-center gap-2">
          {renderLayerPopover(
            "character",
            <Pressable
              aria-label="Customize appearance"
              className="relative z-10 flex flex-col items-center gap-1.5"
            >
              <img
                ref={heroImgRef}
                src={heroSrc}
                alt={name}
                draggable={false}
                className={`h-24 w-24 object-contain ${tintClass}`}
              />
              <div className="flex items-center gap-2">
                <Text size="title" tone="bright" weight="semibold">
                  {name}
                </Text>
                <StateMark
                  kind={enabled ? "done" : "waiting"}
                  label={enabled ? "On" : "Off"}
                />
              </div>
            </Pressable>,
            { side: "bottom", align: "center" },
          )}
          {!enabled ? (
            <Button variant="primary" size="sm" disabled={enabling} onClick={onTurnOn}>
              Turn on
            </Button>
          ) : null}
        </div>

        {/* Middle: 2x2 illustrated capability tiles */}
        <div className="grid w-full max-w-md grid-cols-2 gap-2">
          {capabilities.map((cap) => (
            <div key={cap.id}>
              {renderLayerPopover(
                cap.id,
                <Pressable
                  wash="control"
                  selected={openLayer === cap.id}
                  className="w-full rounded-xl"
                >
                  <Surface
                    tone="card"
                    edge="hairline"
                    radius="xl"
                    className="flex items-center gap-2.5 px-3 py-2.5 text-left"
                  >
                    <img
                      src={cap.src}
                      alt=""
                      aria-hidden="true"
                      draggable={false}
                      className="h-8 w-8 shrink-0 object-contain"
                    />
                    <div className="flex min-w-0 flex-col">
                      <Text size="control" tone="bright" weight="medium">
                        {cap.label}
                      </Text>
                      <Text size="caption" tone="muted">
                        {cap.detail}
                      </Text>
                    </div>
                  </Surface>
                </Pressable>,
                { side: "bottom", align: "center" },
              )}
            </div>
          ))}
        </div>

        {/* Bottom: Agent channel buddy cards */}
        <div className="flex w-full max-w-md flex-col gap-2">
          {visibleChannels.length > 0 ? (
            visibleChannels.map((ch, i) => renderChannelCard(ch, i))
          ) : (
            <Surface tone="card" edge="hairline" radius="xl" className="px-4 py-3 text-center">
              <Text size="meta" tone="muted" wrap>
                No agent channels yet. Create an agent channel and turn on Take runs so Misty can
                delegate work.
              </Text>
            </Surface>
          )}
        </div>
      </div>
    );
  }

  // Desktop layout: Left (capabilities) -> Center (Core hero) -> Right (agent channels) with live bezier curves.
  return (
    <div
      ref={stageRef}
      style={dotGridStyle}
      className="relative flex min-h-[420px] w-full flex-1 items-center justify-center px-8 py-8 select-none"
    >
      {/* Live SVG Bezier Connectors */}
      <svg
        width={stageSize.width}
        height={stageSize.height}
        viewBox={`0 0 ${stageSize.width} ${stageSize.height}`}
        className="pointer-events-none absolute inset-0"
        aria-hidden="true"
      >
        {curves.map((curve) => {
          const lit = curve.active || curve.hovered;
          return (
            <g key={curve.id}>
              <path
                d={curve.d}
                fill="none"
                stroke={
                  curve.active
                    ? "var(--tone-working, #3b82f6)"
                    : lit
                      ? "var(--misty-theme-border-strong)"
                      : "var(--misty-theme-border)"
                }
                strokeWidth={curve.active ? 2 : 1.25}
                strokeOpacity={curve.active ? 0.9 : lit ? 0.85 : 0.65}
              />
              {curve.active ? (
                <circle r="3.5" fill="var(--tone-working, #3b82f6)">
                  <animateMotion dur="1.8s" repeatCount="indefinite" path={curve.d} />
                </circle>
              ) : null}
            </g>
          );
        })}
      </svg>

      <div className="relative z-10 grid w-full max-w-5xl grid-cols-[minmax(190px,230px)_1fr_minmax(220px,260px)] items-center gap-8">
        {/* Left column: 4 illustrated capability nodes */}
        <div className="flex flex-col gap-3">
          {capabilities.map((cap) => (
            <div
              key={cap.id}
              ref={(node) => {
                leftRefs.current[cap.id] = node;
              }}
              onMouseEnter={() => setHoveredId(cap.id)}
              onMouseLeave={() => setHoveredId((prev) => (prev === cap.id ? null : prev))}
            >
              {renderLayerPopover(
                cap.id,
                <Pressable
                  wash="control"
                  selected={openLayer === cap.id}
                  className="w-full rounded-xl"
                >
                  <Surface
                    tone="card"
                    edge="hairline"
                    radius="xl"
                    className="flex items-center gap-3 px-3 py-2.5 text-left"
                  >
                    <img
                      src={cap.src}
                      alt=""
                      aria-hidden="true"
                      draggable={false}
                      className="h-9 w-9 shrink-0 object-contain"
                    />
                    <div className="flex min-w-0 flex-col gap-0.5">
                      <Text size="control" tone="bright" weight="medium">
                        {cap.label}
                      </Text>
                      <Text size="caption" tone="muted">
                        {cap.detail}
                      </Text>
                    </div>
                  </Surface>
                </Pressable>,
                { side: "right", align: "start" },
              )}
            </div>
          ))}
        </div>

        {/* Center: Floating character */}
        <div className="flex flex-col items-center justify-center">
          <div ref={centerRef} className="relative flex flex-col items-center gap-2 px-6 py-4">
            {renderLayerPopover(
              "character",
              <Pressable
                aria-label="Customize appearance"
                className="relative z-10 flex flex-col items-center gap-2"
              >
                <img
                  ref={heroImgRef}
                  src={heroSrc}
                  alt={name}
                  draggable={false}
                  className={`h-32 w-32 object-contain ${tintClass}`}
                />
                <div className="flex items-center gap-2">
                  <Text size="title" tone="bright" weight="semibold">
                    {name}
                  </Text>
                  <StateMark
                    kind={enabled ? "done" : "waiting"}
                    label={enabled ? "On" : "Off"}
                  />
                </div>
              </Pressable>,
              { side: "right", align: "center" },
            )}
            {!enabled ? (
              <Button variant="primary" size="sm" disabled={enabling} onClick={onTurnOn}>
                Turn on
              </Button>
            ) : null}
          </div>
        </div>

        {/* Right column: Agent channel buddy cards */}
        <div className="flex flex-col gap-3">
          {visibleChannels.length > 0 ? (
            visibleChannels.map((ch, i) => renderChannelCard(ch, i))
          ) : (
            <Surface tone="card" edge="hairline" radius="xl" className="flex flex-col gap-2 p-4">
              <Text size="control" tone="bright" weight="medium">
                No agent channels yet
              </Text>
              <Text size="caption" tone="muted" wrap>
                Create an agent channel and turn on Take runs so Misty can delegate work.
              </Text>
              {onCreateChannel ? (
                <Button variant="secondary" size="sm" icon={Plus} onClick={onCreateChannel}>
                  New channel
                </Button>
              ) : null}
            </Surface>
          )}
        </div>
      </div>
    </div>
  );
}
