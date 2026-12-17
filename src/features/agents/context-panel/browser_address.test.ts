import { expect, it } from "vitest";
import { browserAddress } from "./browser_address";

it("keeps web addresses, completes bare names and searches the rest with Google", () => {
  expect(browserAddress("https://example.com/a?b=1")).toBe("https://example.com/a?b=1");
  expect(browserAddress("example.com")).toBe("https://example.com/");
  expect(browserAddress("youtube.com/@ThePrimeTimeagen")).toBe(
    "https://youtube.com/@ThePrimeTimeagen",
  );
  expect(browserAddress("localhost:5173")).toBe("http://localhost:5173/");
  expect(browserAddress("new primeagen videos")).toBe(
    "https://www.google.com/search?q=new%20primeagen%20videos",
  );
  expect(browserAddress("react docs")).toBe("https://www.google.com/search?q=react%20docs");
  expect(browserAddress("  ")).toBeNull();
  expect(browserAddress("javascript:alert(1)")).toBe(
    "https://www.google.com/search?q=javascript%3Aalert(1)",
  );
});

it("keeps development hosts and malformed private addresses out of search", () => {
  expect(browserAddress("localhost:5173?draft=1")).toBe("http://localhost:5173/?draft=1");
  expect(browserAddress("app.localhost:8080/test")).toBe("http://app.localhost:8080/test");
  expect(browserAddress("[::1]:3000/path")).toBe("http://[::1]:3000/path");
  expect(browserAddress("127.0.0.1:65536")).toBeNull();
  expect(browserAddress("localhost:invalid")).toBeNull();
  expect(browserAddress("http://name:secret@localhost:8080")).toBeNull();
});

it("never sends internal paths, invalid ports or file locations to the selected search provider", () => {
  expect(browserAddress("intranet/design?item=1", "kagi")).toBe("https://intranet/design?item=1");
  expect(browserAddress("dev.example:bad/path", "bing")).toBeNull();
  expect(browserAddress("127.0.0.2:8123/path", "kagi")).toBe("http://127.0.0.2:8123/path");
  expect(browserAddress("~/private/file", "bing")).toBeNull();
  expect(browserAddress("file:///Users/me/secrets", "brave")).toBeNull();
  expect(browserAddress("query 📚", "brave")).toBe(
    "https://search.brave.com/search?q=query%20%F0%9F%93%9A",
  );
});
