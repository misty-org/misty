import { describe, expect, it } from "vitest";
import {
  looksLikeAddress,
  pageLabel,
  searchAddress,
  shownAddress,
  webAddress,
} from "./web_address";

describe("webAddress", () => {
  it("keeps a full address as it is", () => {
    expect(webAddress("  https://example.com/a?b=1 ")).toBe("https://example.com/a?b=1");
    expect(webAddress("HTTP://Example.com")).toBe("http://example.com/");
  });

  it("gives a bare domain https", () => {
    expect(webAddress("example.com")).toBe("https://example.com/");
    expect(webAddress("docs.example.co.uk/path")).toBe("https://docs.example.co.uk/path");
  });

  it("opens localhost and the loopback address over http", () => {
    expect(webAddress("localhost:5173")).toBe("http://localhost:5173/");
    expect(webAddress("127.0.0.1:8080/app")).toBe("http://127.0.0.1:8080/app");
  });

  it("searches Google for anything else", () => {
    expect(webAddress("best pizza near me")).toBe(searchAddress("best pizza near me"));
    expect(webAddress("pizza")).toBe("https://www.google.com/search?q=pizza");
    expect(webAddress("a&b")).toBe("https://www.google.com/search?q=a%26b");
  });

  it("gives nothing for empty or broken input", () => {
    expect(webAddress("   ")).toBeNull();
    expect(webAddress("https://")).toBeNull();
  });
});

describe("looksLikeAddress", () => {
  it("tells addresses from searches", () => {
    expect(looksLikeAddress("example.com")).toBe(true);
    expect(looksLikeAddress("localhost")).toBe(true);
    expect(looksLikeAddress("example.com is great")).toBe(false);
    expect(looksLikeAddress("pizza")).toBe(false);
  });
});

describe("shownAddress", () => {
  it("shows the host without www and the rest of the address", () => {
    expect(shownAddress("https://www.example.com/")).toEqual({ host: "example.com", rest: "" });
    expect(shownAddress("https://example.com/a/b?q=1#top")).toEqual({
      host: "example.com",
      rest: "/a/b?q=1#top",
    });
  });

  it("shows nothing for pages that are not on the web", () => {
    expect(shownAddress("about:blank")).toEqual({ host: "", rest: "" });
    expect(shownAddress("not a url")).toEqual({ host: "", rest: "" });
  });
});

describe("pageLabel", () => {
  it("prefers the page's title, then its host, then New tab", () => {
    expect(pageLabel("https://example.com/", "  Example  ")).toBe("Example");
    expect(pageLabel("https://www.example.com/x", " ")).toBe("example.com");
    expect(pageLabel("about:blank", "")).toBe("New tab");
  });
});
