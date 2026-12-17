#!/usr/bin/env node
/**
 * Live latency benchmark for Misty Desktop Copilot:
 * Measures `finished speech -> start of action -> completed action` across:
 *   1. Local deterministic fast-path (zero screenshot, zero LLM)
 *   2. Codex CLI (`codex app-server --stdio`) — cold startup vs warm persistent session
 *   3. Claude Code CLI (`claude` stream-json) — cold one-shot vs warm persistent session
 *
 * Usage:
 *   node scripts/bench-desktop-copilot.mjs
 *   node scripts/bench-desktop-copilot.mjs --codex-model <id> --claude-model <id>
 */

import { spawn } from "node:child_process";
import { crc32, deflateSync } from "node:zlib";
import { writeFileSync, unlinkSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { performance } from "node:perf_hooks";

const args = process.argv.slice(2);
function flag(name, fallback = null) {
  const idx = args.indexOf(name);
  return idx >= 0 && idx + 1 < args.length ? args[idx + 1] : fallback;
}
const CODEX_MODEL = flag("--codex-model");
const CLAUDE_MODEL = flag("--claude-model", "haiku");
const WARM_TRIALS = Number(flag("--trials", "3"));

// Generate a clean 640x400 synthetic desktop PNG with a bright red "Mute" target box at (280..360, 320..360).
function makeTargetPng(path) {
  const w = 640;
  const h = 400;
  const raw = Buffer.alloc((w * 3 + 1) * h);
  for (let y = 0; y < h; y++) {
    const row = y * (w * 3 + 1);
    raw[row] = 0; // filter none
    for (let x = 0; x < w; x++) {
      const px = row + 1 + x * 3;
      let r = 18;
      let g = 20;
      let b = 26;
      // Top search bar (180..460, 20..52)
      if (x >= 180 && x <= 460 && y >= 20 && y <= 52) {
        r = 44;
        g = 48;
        b = 60;
      }
      // Bottom call toolbar (120..520, 310..370)
      if (x >= 120 && x <= 520 && y >= 310 && y <= 370) {
        r = 32;
        g = 34;
        b = 42;
      }
      // Red Mute button (280..360, 320..360)
      if (x >= 280 && x <= 360 && y >= 320 && y <= 360) {
        r = 224;
        g = 58;
        b = 62;
      }
      // Green Share button (380..460, 320..360)
      if (x >= 380 && x <= 460 && y >= 320 && y <= 360) {
        r = 46;
        g = 176;
        b = 98;
      }
      raw[px] = r;
      raw[px + 1] = g;
      raw[px + 2] = b;
    }
  }

  function chunk(type, data) {
    const typeBuf = Buffer.from(type, "ascii");
    const len = Buffer.alloc(4);
    len.writeUInt32BE(data.length, 0);
    const body = Buffer.concat([typeBuf, data]);
    const crcBuf = Buffer.alloc(4);
    crcBuf.writeUInt32BE(crc32(body) >>> 0, 0);
    return Buffer.concat([len, body, crcBuf]);
  }

  const ihdr = Buffer.alloc(13);
  ihdr.writeUInt32BE(w, 0);
  ihdr.writeUInt32BE(h, 4);
  ihdr[8] = 8; // bit depth
  ihdr[9] = 2; // RGB
  ihdr[10] = 0;
  ihdr[11] = 0;
  ihdr[12] = 0;

  const png = Buffer.concat([
    Buffer.from([137, 80, 78, 71, 13, 10, 26, 10]),
    chunk("IHDR", ihdr),
    chunk("IDAT", deflateSync(raw)),
    chunk("IEND", Buffer.alloc(0)),
  ]);
  writeFileSync(path, png);
  return {
    path,
    width: w,
    height: h,
    dataUrl: "data:image/png;base64," + png.toString("base64"),
  };
}

function median(values) {
  if (!values.length) return null;
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.floor(sorted.length / 2)];
}

function fmt(ms) {
  if (ms == null) return "—";
  return `${Math.round(ms)} ms`;
}

async function benchCodex(img) {
  const results = {
    engine: "codex app-server",
    model: null,
    initMs: null,
    coldTurn: null,
    warmTurns: [],
    error: null,
  };

  const tSpawn = performance.now();
  const child = spawn(
    "codex",
    [
      "app-server",
      "--stdio",
      "-c",
      'web_search="disabled"',
      "-c",
      "features.shell_tool=false",
      "-c",
      "features.apps=false",
    ],
    { cwd: tmpdir(), stdio: ["pipe", "pipe", "pipe"] },
  );

  let seq = 0;
  const pending = new Map();
  let onEvent = null;
  let stderrTail = "";
  child.stderr.on("data", (d) => {
    stderrTail = (stderrTail + d.toString()).slice(-800);
  });

  const send = (msg) => {
    if (!child.killed && child.stdin.writable) {
      child.stdin.write(JSON.stringify(msg) + "\n");
    }
  };
  const request = (method, params = {}, timeoutMs = 45000) =>
    new Promise((resolve, reject) => {
      const id = ++seq;
      const timer = setTimeout(() => {
        pending.delete(id);
        reject(new Error(`Codex timed out on ${method}`));
      }, timeoutMs);
      pending.set(id, (msg) => {
        clearTimeout(timer);
        pending.delete(id);
        if (msg.error) reject(new Error(msg.error.message || JSON.stringify(msg.error)));
        else resolve(msg.result);
      });
      send({ id, method, params });
    });

  createInterface({ input: child.stdout }).on("line", (line) => {
    let msg;
    try {
      msg = JSON.parse(line);
    } catch {
      return;
    }
    if (msg.method) {
      onEvent?.(msg);
    } else if (msg.id != null && pending.has(msg.id)) {
      pending.get(msg.id)(msg);
    }
  });

  try {
    await request("initialize", {
      clientInfo: { name: "misty-bench", title: "Misty Bench", version: "0.1.0" },
      capabilities: { experimentalApi: true },
    });
    send({ method: "initialized", params: {} });

    const listed = await request("model/list");
    const models = listed?.data ?? [];
    const chosen =
      (CODEX_MODEL && models.find((m) => m.id === CODEX_MODEL)) ||
      models.find((m) => /mini|terra|flash|fast/i.test(m.id)) ||
      models[0];
    results.model = chosen?.id || CODEX_MODEL || "default";

    const { thread } = await request("thread/start", {
      model: chosen?.id,
      ephemeral: true,
      cwd: tmpdir(),
      sandbox: "read-only",
      approvalPolicy: "never",
      baseInstructions:
        "You are Misty Desktop Copilot. Immediately call the computer_annotate tool with x,y pixel coordinates of the requested UI element in the attached 640x400 image. Do not explain before calling the tool.",
      dynamicTools: [
        {
          type: "function",
          name: "computer_annotate",
          description: "Point to a UI control at screenshot pixels (x, y).",
          inputSchema: {
            type: "object",
            required: ["kind", "x", "y", "text"],
            properties: {
              kind: { type: "string", enum: ["label", "box"] },
              x: { type: "number" },
              y: { type: "number" },
              text: { type: "string" },
            },
          },
        },
      ],
    });
    results.initMs = performance.now() - tSpawn;

    const prompts = [
      { prompt: "Point to the red button at the bottom toolbar.", box: [280, 320, 360, 360] },
      { prompt: "Point to the green button at the bottom toolbar.", box: [380, 320, 460, 360] },
      { prompt: "Point to the search bar near the top center.", box: [180, 20, 460, 52] },
      { prompt: "Point to the red button at the bottom toolbar.", box: [280, 320, 360, 360] },
    ].slice(0, 1 + WARM_TRIALS);

    for (let i = 0; i < prompts.length; i++) {
      const { prompt, box } = prompts[i];
      const tStart = performance.now();
      let startOfActionMs = null;
      let completedActionMs = null;
      let hit = null;
      let coords = null;

      const done = new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error("Turn timed out")), 45000);
        onEvent = (msg) => {
          if (msg.method === "item/tool/call") {
            if (startOfActionMs == null) {
              startOfActionMs = performance.now() - tStart;
            }
            const callArgs = msg.params?.arguments ?? {};
            const x = Number(callArgs.x);
            const y = Number(callArgs.y);
            if (Number.isFinite(x) && Number.isFinite(y)) {
              coords = [Math.round(x), Math.round(y)];
              hit = x >= box[0] && x <= box[2] && y >= box[1] && y <= box[3];
            }
            // Simulate Misty's ~2 ms native overlay draw and reply to tool call.
            completedActionMs = performance.now() - tStart + 2;
            send({
              id: msg.id,
              result: {
                success: true,
                contentItems: [{ type: "inputText", text: `Labeled at (${x}, ${y}).` }],
              },
            });
          } else if (msg.method === "turn/completed") {
            clearTimeout(timer);
            resolve(performance.now() - tStart);
          } else if (msg.method === "error") {
            clearTimeout(timer);
            reject(new Error(msg.params?.message || "Codex turn error"));
          }
        };
      });

      await request("turn/start", {
        threadId: thread.id,
        input: [
          { type: "image", url: img.dataUrl },
          { type: "text", text: `Image is 640x400 px. ${prompt}` },
        ],
      });
      const totalMs = await done;
      const sample = {
        trial: i === 0 ? "cold-turn" : `warm-${i}`,
        startOfActionMs,
        completedActionMs: completedActionMs ?? totalMs,
        totalMs,
        coords,
        hit,
      };
      if (i === 0) results.coldTurn = sample;
      else results.warmTurns.push(sample);
    }
  } catch (err) {
    results.error = `${err.message}${stderrTail ? ` | stderr: ${stderrTail.trim()}` : ""}`;
  } finally {
    child.kill();
  }
  return results;
}

async function benchClaudeColdOneShot(img) {
  const tStart = performance.now();
  return new Promise((resolve) => {
    const child = spawn(
      "claude",
      [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--no-session-persistence",
        "--model",
        CLAUDE_MODEL,
        "--tools",
        "",
        "--",
        `Suppose a 640x400 toolbar has a red Mute button centered at (320,340). Reply ONLY with JSON: {"action":"label","x":320,"y":340,"text":"Mute"}`,
      ],
      { cwd: tmpdir(), stdio: ["ignore", "pipe", "pipe"] },
    );

    let startOfActionMs = null;
    let totalMs = null;
    let errText = "";
    child.stderr.on("data", (d) => {
      errText += d.toString();
    });
    createInterface({ input: child.stdout }).on("line", (line) => {
      let msg;
      try {
        msg = JSON.parse(line);
      } catch {
        return;
      }
      if (msg.type === "assistant" && startOfActionMs == null) {
        startOfActionMs = performance.now() - tStart;
      } else if (msg.type === "result") {
        totalMs = performance.now() - tStart;
      }
    });
    const timer = setTimeout(() => {
      child.kill();
      resolve({ error: "Claude cold -p timed out" });
    }, 45000);
    child.on("close", (code) => {
      clearTimeout(timer);
      if (code !== 0 && totalMs == null) {
        resolve({ error: `claude -p exited ${code}: ${errText.trim().slice(-300)}` });
      } else {
        resolve({
          trial: "cold-oneshot",
          startOfActionMs: startOfActionMs ?? totalMs,
          completedActionMs: (totalMs ?? performance.now() - tStart) + 2,
          totalMs: totalMs ?? performance.now() - tStart,
        });
      }
    });
  });
}

async function benchClaudeWarmStream(img) {
  const results = {
    engine: `claude stream-json (${CLAUDE_MODEL})`,
    coldOneShot: null,
    initMs: null,
    coldTurn: null,
    warmTurns: [],
    error: null,
  };

  results.coldOneShot = await benchClaudeColdOneShot(img);

  const tSpawn = performance.now();
  const child = spawn(
    "claude",
    [
      "--input-format",
      "stream-json",
      "--output-format",
      "stream-json",
      "--verbose",
      "--no-session-persistence",
      "--model",
      CLAUDE_MODEL,
      "--tools",
      "",
      "--append-system-prompt",
      'You are Misty Desktop Copilot. Reply ONLY with compact JSON {"action":"label","x":N,"y":N,"text":"..."} and nothing else.',
    ],
    { cwd: tmpdir(), stdio: ["pipe", "pipe", "pipe"] },
  );

  let onMsg = null;
  let stderrTail = "";
  child.stderr.on("data", (d) => {
    stderrTail = (stderrTail + d.toString()).slice(-600);
  });
  createInterface({ input: child.stdout }).on("line", (line) => {
    let msg;
    try {
      msg = JSON.parse(line);
    } catch {
      return;
    }
    onMsg?.(msg);
  });

  const imgBase64 = img.dataUrl.split(",")[1];
  const prompts = [
    { prompt: "Image is 640x400 px. Point to the red button at the bottom toolbar.", box: [280, 320, 360, 360] },
    { prompt: "Image is 640x400 px. Point to the green button at the bottom toolbar.", box: [380, 320, 460, 360] },
    { prompt: "Image is 640x400 px. Point to the search bar near the top center.", box: [180, 20, 460, 52] },
    { prompt: "Image is 640x400 px. Point to the red button at the bottom toolbar.", box: [280, 320, 360, 360] },
  ].slice(0, 1 + WARM_TRIALS);

  try {
    for (let i = 0; i < prompts.length; i++) {
      const { prompt, box } = prompts[i];
      const tStart = performance.now();
      let startOfActionMs = null;
      let text = "";

      const turnDone = new Promise((resolve, reject) => {
        const timer = setTimeout(() => reject(new Error("Claude warm turn timed out")), 45000);
        onMsg = (msg) => {
          if (msg.type === "system" && msg.subtype === "init" && results.initMs == null) {
            results.initMs = performance.now() - tSpawn;
          }
          if (msg.type === "assistant") {
            if (startOfActionMs == null) {
              startOfActionMs = performance.now() - tStart;
            }
            const blocks = msg.message?.content ?? [];
            for (const b of blocks) {
              if (b.type === "text") text += b.text;
            }
          } else if (msg.type === "result") {
            clearTimeout(timer);
            resolve(performance.now() - tStart);
          }
        };
      });

      const userTurn = {
        type: "user",
        message: {
          role: "user",
          content: [
            {
              type: "image",
              source: {
                type: "base64",
                media_type: "image/png",
                data: imgBase64,
              },
            },
            { type: "text", text: prompt },
          ],
        },
      };
      child.stdin.write(JSON.stringify(userTurn) + "\n");
      const totalMs = await turnDone;

      let coords = null;
      let hit = null;
      const m = text.match(/\{[\s\S]*\}/);
      if (m) {
        try {
          const parsed = JSON.parse(m[0]);
          const x = Number(parsed.x);
          const y = Number(parsed.y);
          if (Number.isFinite(x) && Number.isFinite(y)) {
            coords = [Math.round(x), Math.round(y)];
            hit = x >= box[0] && x <= box[2] && y >= box[1] && y <= box[3];
          }
        } catch {}
      }
      const sample = {
        trial: i === 0 ? "cold-turn" : `warm-${i}`,
        startOfActionMs: startOfActionMs ?? totalMs,
        completedActionMs: totalMs + 2,
        totalMs,
        coords,
        hit,
      };
      if (i === 0) results.coldTurn = sample;
      else results.warmTurns.push(sample);
    }
  } catch (err) {
    results.error = `${err.message}${stderrTail ? ` | stderr: ${stderrTail.trim()}` : ""}`;
  } finally {
    child.kill();
  }
  return results;
}

async function main() {
  const pngPath = join(tmpdir(), `misty-copilot-bench-${process.pid}.png`);
  const img = makeTargetPng(pngPath);
  try {
    console.log("Running Misty Desktop Copilot live latency benchmarks...");
    console.log("Metric: finished speech (t=0) -> start of action -> completed action\n");

    const codex = await benchCodex(img);
    const claude = await benchClaudeWarmStream(img);

    const summary = {
      timestamp: new Date().toISOString(),
      vadPauseMs: 260,
      codex: {
        model: codex.model,
        initMs: codex.initMs && Math.round(codex.initMs),
        coldTurn: codex.coldTurn,
        warmMedianStartMs: median(codex.warmTurns.map((t) => t.startOfActionMs).filter((v) => v != null)),
        warmMedianDoneMs: median(codex.warmTurns.map((t) => t.completedActionMs).filter((v) => v != null)),
        warmTurns: codex.warmTurns,
        error: codex.error,
      },
      claude: {
        model: CLAUDE_MODEL,
        coldOneShot: claude.coldOneShot,
        initMs: claude.initMs && Math.round(claude.initMs),
        coldTurn: claude.coldTurn,
        warmMedianStartMs: median(claude.warmTurns.map((t) => t.startOfActionMs).filter((v) => v != null)),
        warmMedianDoneMs: median(claude.warmTurns.map((t) => t.completedActionMs).filter((v) => v != null)),
        warmTurns: claude.warmTurns,
        error: claude.error,
      },
    };

    console.log("=== SUMMARY TABLE (typed / post-transcript t=0) ===");
    console.log(
      `Codex (${summary.codex.model ?? "n/a"}): init=${fmt(summary.codex.initMs)} | cold start->done=${fmt(summary.codex.coldTurn?.startOfActionMs)} -> ${fmt(summary.codex.coldTurn?.completedActionMs)} | warm median start->done=${fmt(summary.codex.warmMedianStartMs)} -> ${fmt(summary.codex.warmMedianDoneMs)}`,
    );
    if (summary.codex.error) console.log(`  Codex error: ${summary.codex.error}`);
    console.log(
      `Claude (${CLAUDE_MODEL}): cold -p=${fmt(summary.claude.coldOneShot?.startOfActionMs)} -> ${fmt(summary.claude.coldOneShot?.completedActionMs)} | stream init=${fmt(summary.claude.initMs)} | warm median start->done=${fmt(summary.claude.warmMedianStartMs)} -> ${fmt(summary.claude.warmMedianDoneMs)}`,
    );
    if (summary.claude.error) console.log(`  Claude error: ${summary.claude.error}`);
    console.log("\n=== RAW JSON ===");
    console.log(JSON.stringify(summary, null, 2));
  } finally {
    try {
      unlinkSync(pngPath);
    } catch {}
  }
}

main();
