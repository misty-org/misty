import { expect, it, vi } from "vitest";
import { terminalGraphicsStream } from "./terminal_graphics_stream";

const alternate = "\x1b[?1049h";
const apc = (body: string) => "\x1b_G" + body + "\x1b\\";
const inert = "\x1b_\x1b\\";
const upload = "a=t,t=d,f=24,s=1,v=1,i=32000,q=2,m=0;";
const red = apc(upload + "/wAA");
const placement =
  "\x1b[2;5H" + apc("a=p,i=32000,p=43,c=2,r=3,z=-1,C=1,q=2,x=1,y=2,w=1,h=1,X=2,Y=3;");
const first = apc("a=t,t=d,f=24,s=1025,v=1,i=32000,q=2,m=1;" + "A".repeat(4096));
const last = apc("m=0;/wAA");

function fixture() {
  const display = { upload: vi.fn(), place: vi.fn(), remove: vi.fn(), clear: vi.fn() };
  return { ...terminalGraphicsStream(display), display };
}

it("accepts the pinned donor grammar at every stream boundary without altering surrounding text", () => {
  const { filter, display } = fixture();
  const sequence =
    alternate +
    "hello\x1b7" +
    red +
    placement +
    apc("a=d,d=i,i=32000,p=43,q=2;") +
    apc("a=d,d=I,i=32000,q=2;") +
    "\x1b8world";
  const text = [...sequence].map(filter).join("");
  expect(text).toBe(
    alternate + "hello\x1b7" + inert + "\x1b[2;5H" + inert.repeat(3) + "\x1b8world",
  );
  expect(display.upload).toHaveBeenCalledExactlyOnceWith(
    { id: 32000, format: 24, width: 1, height: 1 },
    Uint8Array.of(255, 0, 0),
  );
  expect(display.place).toHaveBeenCalledExactlyOnceWith({
    id: 32000,
    key: 43,
    col: 4,
    row: 1,
    cols: 2,
    rows: 3,
    z: -1,
    x: 1,
    y: 2,
    w: 1,
    h: 1,
    offsetX: 2,
    offsetY: 3,
  });
  expect(display.remove.mock.calls).toEqual([[32000, 43], [32000]]);
});

it("joins only complete adjacent 3072-byte chunks in an active alternate buffer", () => {
  const { filter, display, clear } = fixture();
  filter(red + alternate + first);
  expect(display.upload).not.toHaveBeenCalled();
  filter(last);
  const pixels = display.upload.mock.calls[0][1];
  expect(pixels.length).toBe(3075);
  expect([...pixels.slice(-3)]).toEqual([255, 0, 0]);
  display.upload.mockClear();
  for (const interruption of ["text", "\x1bc", "\x1b[?1049l", apc("m=1;AA=="), apc("a=q,i=2;")])
    filter(alternate + first + interruption + last);
  filter(alternate + first);
  clear();
  filter(alternate + last);
  filter(red.slice(0, -5));
  clear();
  filter(alternate + red.slice(-5));
  expect(display.upload).not.toHaveBeenCalled();
});

it("rejects file, temporary, shared, query, unbounded, invalid and mismatched uploads", () => {
  const { filter, display } = fixture();
  filter(alternate);
  for (const replacement of ["t=f", "t=t", "t=s", "t=d,o=z", "t=d,t=d", "t=http"])
    filter(apc(upload.replace("t=d", replacement) + "YWJj"));
  for (const fields of [
    upload.replace("a=t", "a=q"),
    upload.replace("q=2", "q=0"),
    upload.replace("f=24", "f=42"),
    upload.replace("s=1", "s=0"),
    upload.replace("s=1", "s=4097"),
    upload.replace("i=32000", "i=4294967296"),
    upload.replace("f=24,s=1,v=1", "f=100,s=4096,v=4096"),
    upload.replace("m=0", "m=1"),
  ])
    filter(apc(fields + "/wAA"));
  for (const body of ["", "AAAAAA==", "AAA-", "////=", "A".repeat(4100)])
    filter(apc(upload + body));
  filter(apc("a=p,i=32000,p=43,c=2,r=3,z=1,C=1,q=2;"));
  filter("\x1b[249;500H" + apc("a=p,i=32000,p=43,c=2,r=3,z=1,C=1,q=2;"));
  expect(display.upload).not.toHaveBeenCalled();
  expect(display.place).not.toHaveBeenCalled();
  filter(red);
  expect(display.upload).toHaveBeenCalledOnce();
});

it("discards an oversized continuation through the terminator and never injects terminal queries", () => {
  const { filter, display } = fixture();
  filter(alternate + first);
  expect(filter("\x1b_Gm=0;" + "A".repeat(4096))).toBe("");
  expect(filter("A".repeat(256 * 1024) + "\x1b[6n\x1b]52;c;dGVzdA==\x07\x1b")).toBe("");
  expect(filter("\\ok")).toBe(inert + "ok");
  expect(filter("\x1b[5" + apc("m=0;\x1b[6n") + "n")).toBe("\x1b[5" + inert + "n");
  filter(last);
  expect(display.upload).not.toHaveBeenCalled();
  filter(red);
  expect(display.upload).toHaveBeenCalledOnce();
});

it("bounds pending PNG data across thousands of individually valid packets", () => {
  const { filter, display } = fixture();
  filter(alternate + first.replace("f=24", "f=100"));
  const part = apc("m=1;" + "A".repeat(4096));
  for (let i = 0; i < 2731; i++) filter(part);
  filter(last);
  expect(display.upload).not.toHaveBeenCalled();
  filter(red);
  expect(display.upload).toHaveBeenCalledOnce();
});
