import { describe, expect, it } from "vitest";
import { isTyping } from "./keys";

const keyOn = (el: HTMLElement, key = "s") => ({ target: el, key }) as unknown as KeyboardEvent;

describe("isTyping", () => {
  it("los campos de texto bloquean los atajos de una tecla", () => {
    const text = document.createElement("input");
    expect(isTyping(keyOn(text))).toBe(true);
    expect(isTyping(keyOn(document.createElement("textarea")))).toBe(true);
  });

  it("un deslizador o una casilla con el foco no bloquean los atajos", () => {
    const range = document.createElement("input");
    range.type = "range";
    const check = document.createElement("input");
    check.type = "checkbox";
    expect(isTyping(keyOn(range))).toBe(false);
    expect(isTyping(keyOn(range, " "))).toBe(false);
    // Las flechas mueven el deslizador, no el cabezal.
    expect(isTyping(keyOn(range, "ArrowRight"))).toBe(true);
    expect(isTyping(keyOn(check))).toBe(false);
    expect(isTyping(keyOn(document.createElement("button")))).toBe(false);
  });
});
