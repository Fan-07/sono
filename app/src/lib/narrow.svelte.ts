// Whether Sono is laid out for a phone: the same rule as the @media lines in the styles.
class Narrow {
  on = $state(false);
  constructor() {
    if (typeof matchMedia !== "function") return;
    const m = matchMedia("(max-width: 700px), (pointer: coarse) and (max-height: 500px)");
    this.on = m.matches;
    m.addEventListener("change", () => (this.on = m.matches));
  }
}

export const narrow = new Narrow();
