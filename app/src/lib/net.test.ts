import { describe, expect, it } from "vitest";
import { net } from "./net.svelte";

describe("net", () => {
  it("starts online and runs 'back online' only on the way back", () => {
    expect(net.online).toBe(true);
    let back = 0;
    const stop = net.onBack(() => back++);
    net.set(true); // online to online: nothing came back
    expect(back).toBe(0);
    net.set(false);
    expect(net.online).toBe(false);
    net.set(false);
    expect(back).toBe(0);
    net.set(true);
    expect(back).toBe(1);
    stop();
    net.set(false);
    net.set(true);
    expect(back).toBe(1);
  });
});
