import { describe, expect, it, vi } from "vitest";
import { FAR_ENOUGH, follow, FURTHEST, isPull, pull } from "./pull.svelte";

describe("pull to refresh", () => {
  it("needs a real pull, not a nudge", () => {
    expect(follow(40)).toBeLessThan(FAR_ENOUGH);
    expect(follow(260)).toBeGreaterThan(FAR_ENOUGH);
    expect(follow(5000)).toBeLessThanOrEqual(FURTHEST);
    expect(follow(-50)).toBe(0);
  });

  it("leaves sideways swipes and scrolling down alone", () => {
    expect(isPull(2, 3)).toBeNull();
    expect(isPull(2, 30)).toBe(true);
    expect(isPull(30, 25)).toBe(false);
    expect(isPull(0, -30)).toBe(false);
  });

  it("refreshes once when let go far enough down, and not before", async () => {
    vi.useFakeTimers();
    const f = vi.fn(async () => {});
    const off = pull.onRefresh(f);
    pull.move(40);
    await pull.letGo();
    pull.move(400);
    await pull.letGo(true); // a phone call, a second finger
    expect(f).not.toHaveBeenCalled();
    pull.move(400);
    const done = pull.letGo();
    expect(pull.busy).toBe(true);
    expect(pull.ready).toBe(false);
    await vi.advanceTimersByTimeAsync(700);
    await done;
    expect(f).toHaveBeenCalledOnce();
    expect(pull.busy).toBe(false);
    off();
    expect(pull.ready).toBe(false);
    vi.useRealTimers();
  });
});
