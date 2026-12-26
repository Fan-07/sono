import { describe, expect, it } from "vitest";
import { plain, readingTime } from "./plain";

describe("errors in plain words", () => {
  it("never shows a crash as it is", () => {
    const said = plain(`task 119 panicked with message "end byte index 18 is not a char boundary; it is inside 'Ɇ' (bytes 17..19 of string)"`);
    expect(said).toBe("Something went wrong inside Sono. Try that again.");
  });

  it.each([
    ["No space left on device (os error 28)", /no room/],
    ["error sending request for url (https://api.example.com/x?key=1)", /Couldn't connect/],
    ["http status: 503", /isn't answering/],
    ["expected value at line 1 column 1", /couldn't read/],
    ["TypeError: x is not a function", /inside Sono/],
  ])("explains %s", (raw, words) => {
    expect(plain(raw)).toMatch(words);
  });

  it.each(["Wrong passphrase", "Added to queue", "“Relay” plays offline now", "Saved Song 500 Miles to your library", "Downloading 12 songs…", "404 songs added to Road trip"])("leaves %s alone", (said) => {
    expect(plain(said)).toBe(said);
  });

  it("keeps long messages up longer", () => {
    expect(readingTime("Undone")).toBeLessThan(2000);
    expect(readingTime("x".repeat(90))).toBeGreaterThan(5000);
  });
});
