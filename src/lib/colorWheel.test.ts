import { describe, expect, it } from "vitest";
import { wheelJoin, wheelSplit } from "./colorWheel";

describe("rueda de color", () => {
  it("hacia arriba es rojo, a la derecha amarillo verdoso y abajo cian", () => {
    const s = { neutral: 0, range: 0.2 };
    const up = wheelJoin(0, 0, -1, s);
    expect(up[0]).toBeCloseTo(0.2, 4);
    expect(up[1]).toBeCloseTo(-0.1, 4);
    expect(up[2]).toBeCloseTo(-0.1, 4);
    const right = wheelJoin(0, 1, 0, s);
    expect(right[1]).toBeGreaterThan(0.15);
    expect(right[2]).toBeLessThan(-0.15);
    const down = wheelJoin(0, 0, 1, s);
    expect(down[0]).toBeCloseTo(-0.2, 4);
  });

  it("ida y vuelta: el punto y el nivel se recuperan", () => {
    for (const s of [{ neutral: 0, range: 0.15 }, { neutral: 1, range: 0.3 }, { neutral: 1, range: 0.5, log: true }]) {
      for (const [level, x, y] of [[0, 0, 0], [0.1, 0.3, -0.4], [-0.2, -0.7, 0.2]] as const) {
        const back = wheelSplit(wheelJoin(level, x, y, s), s);
        expect(back.level).toBeCloseTo(level, 3);
        expect(back.x).toBeCloseTo(x, 3);
        expect(back.y).toBeCloseTo(y, 3);
      }
    }
    // Fuera de la rueda se queda en el borde.
    const s = { neutral: 0, range: 0.1 };
    const edge = wheelSplit(wheelJoin(0, 3, 4, s), s);
    expect(Math.hypot(edge.x, edge.y)).toBeCloseTo(1, 3);
  });

  it("gamma: el nivel es logarítmico (el doble y la mitad)", () => {
    const s = { neutral: 1, range: 0.5, log: true };
    expect(wheelJoin(1, 0, 0, s)).toEqual([2, 2, 2]);
    expect(wheelJoin(-1, 0, 0, s)).toEqual([0.5, 0.5, 0.5]);
  });
});
