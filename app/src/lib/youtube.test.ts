import { describe, expect, it } from "vitest";
import { frameUrl, read, videoId } from "./youtube";

describe("youtube's player", () => {
  it("only takes results that are videos", () => {
    expect(videoId({ id: "youtube:jfKfPfyJRdk", source: "youtube" })).toBe("jfKfPfyJRdk");
    expect(videoId({ id: "youtube:nope", source: "youtube" })).toBeNull();
    expect(videoId({ id: 'youtube:"><script>x', source: "youtube" })).toBeNull();
    expect(videoId({ id: "ytm:jfKfPfyJRdk", source: "ytm" })).toBeNull();
  });
  it("sits in the window, or in Sono's own page", () => {
    expect(frameUrl("jfKfPfyJRdk", "http://127.0.0.1:9/youtube", "tauri://localhost")).toBe("http://127.0.0.1:9/youtube?v=jfKfPfyJRdk");
    expect(frameUrl("jfKfPfyJRdk", null, "http://tauri.localhost")).toContain("youtube.com/embed/jfKfPfyJRdk?enablejsapi=1");
  });
  it("understands what the player says", () => {
    expect(read('{"event":"onReady","info":null}')).toEqual({ kind: "alive" });
    expect(read('{"event":"onStateChange","info":1}')).toEqual({ kind: "playing" });
    expect(read('{"event":"infoDelivery","info":{"playerState":0}}')).toEqual({ kind: "ended" });
    expect(read('{"event":"onError","info":150}')).toMatchObject({ kind: "refused", why: expect.stringContaining("owner") });
    expect(read('{"event":"onError","info":{"errorCode":100}}')).toMatchObject({ kind: "refused", why: expect.stringContaining("removed") });
    for (const junk of ["", "hello", null, 4, "{}", { a: 1 }]) expect(read(junk)).toBeNull();
  });
});
