import { createHmac } from "node:crypto";
import { test, expect } from "@playwright/test";
import { installMockMobileHost, MOCK_USER } from "./mock_mobile_host";

// Opt in with MISTY_TEST_LIVEKIT=1 and a disposable loopback LiveKit dev server.
// Use port 17880 for signaling and enable TURN UDP for WebKit loopback ICE.
test("LiveKit connects, publishes media, returns from the mini player and leaves", async ({
  page,
}, info) => {
  test.skip(process.env.MISTY_TEST_LIVEKIT !== "1", "Requires a local LiveKit test server");
  const b64 = (value: unknown) => Buffer.from(JSON.stringify(value)).toString("base64url");
  const room = "space:spc_studio:voice:voice_1";
  const payload =
    b64({ alg: "HS256", typ: "JWT" }) +
    "." +
    b64({
      iss: "devkey",
      sub: MOCK_USER.id,
      name: "Ava",
      exp: Math.floor(Date.now() / 1000) + 120,
      video: { roomJoin: true, room, canPublish: true, canSubscribe: true },
    });
  const token = payload + "." + createHmac("sha256", "secret").update(payload).digest("base64url");
  await installMockMobileHost(page, {
    signedIn: true,
    work: true,
    chats: true,
    livekit: { url: "ws://127.0.0.1:17880", token },
  });
  const errors: string[] = [];
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("console", (m) => {
    if (m.text().startsWith("Call microphone failed")) errors.push("Microphone failed");
  });
  // Never request a real microphone or camera. Feed the SDK generated media.
  await page.goto("/");
  await page.evaluate(() => {
    const sources: unknown[] = [];
    Object.defineProperty(MediaDevices.prototype, "getUserMedia", {
      configurable: true,
      value: async (constraints: MediaStreamConstraints) => {
        const stream = new MediaStream();
        if (constraints?.audio) {
          const audio = new AudioContext();
          const oscillator = audio.createOscillator();
          const gain = audio.createGain();
          gain.gain.value = 0.001;
          const dest = audio.createMediaStreamDestination();
          oscillator.connect(gain).connect(dest);
          oscillator.start();
          sources.push(audio, oscillator, dest);
          stream.addTrack(dest.stream.getAudioTracks()[0]!);
        }
        if (constraints?.video) {
          const canvas = document.createElement("canvas");
          const ctx = canvas.getContext("2d")!;
          const timer = setInterval(() => ctx.fillRect(0, 0, 10, 10), 100);
          const track = canvas.captureStream(10).getVideoTracks()[0]!;
          track.addEventListener("ended", () => clearInterval(timer));
          stream.addTrack(track);
        }
        return stream;
      },
    });
  });

  const button = (name: string) => page.getByRole("button", { name, exact: true });
  await page.getByRole("tab", { name: "Chats" }).tap();
  await page.getByText("Studio audio", { exact: true }).tap();
  await button("Join").tap();
  await expect(button("Mute")).toBeEnabled({ timeout: 12000 });
  await page.screenshot({ path: info.outputPath("connected.png"), scale: "css" });
  await button("Mute").tap();
  await expect(button("Unmute")).toBeVisible();
  await button("Unmute").tap();
  await expect(button("Mute")).toBeEnabled();
  await button("Turn camera on").tap();
  await expect(button("Turn camera off")).toBeVisible({ timeout: 7000 });
  await button("Turn camera off").tap();
  await button("Transcript").tap();
  await expect(button("Hide transcript")).toBeVisible();
  await button("Hide transcript").tap();
  await button("Back").tap();
  await button("Go back to the call").tap();
  await button("Leave").tap();
  await expect(button("Join")).toBeVisible({ timeout: 5000 });
  expect(errors).toEqual([]);
});
