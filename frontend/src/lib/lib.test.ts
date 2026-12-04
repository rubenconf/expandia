import { describe, expect, it } from "vitest";

import { gridKey, pointKey } from "./cache";
import { distanceKm, fmtDistance, inRing } from "./geo";
import { circleBounds, displayScore, scoreCss } from "./heatmap";

describe("geo", () => {
  it("measures great-circle distances", () => {
    // Lleida → Barcelona, about 130 km in a straight line.
    expect(distanceKm(41.614, 0.6247, 41.3874, 2.1686)).toBeCloseTo(131, 0);
    expect(distanceKm(41.6, 0.6, 41.6, 0.6)).toBe(0);
  });

  it("formats distances", () => {
    expect(fmtDistance(0.4321)).toBe("432 m");
    expect(fmtDistance(2.345)).toBe("2.3 km");
  });

  it("tests points against a ring", () => {
    const square = [
      [0, 0],
      [2, 0],
      [2, 2],
      [0, 2],
    ];
    expect(inRing(1, 1, square)).toBe(true);
    expect(inRing(3, 1, square)).toBe(false);
  });
});

describe("heatmap", () => {
  it("stretches scores onto a fixed color scale", () => {
    expect(displayScore(28)).toBe(0);
    expect(displayScore(48)).toBe(50);
    expect(displayScore(68)).toBe(100);
    expect(displayScore(95)).toBe(100);
  });

  it("colors poor areas red and good ones green", () => {
    expect(scoreCss(0)).toBe("rgb(153, 27, 27)");
    expect(scoreCss(100)).toBe("rgb(20, 110, 60)");
  });

  it("bounds a circle wider in longitude than in latitude", () => {
    const [[w, s], [e, n]] = circleBounds(0.62, 41.61, 5);
    expect(n - s).toBeCloseTo(10 / 111, 5);
    expect(e - w).toBeGreaterThan(n - s);
  });
});

describe("cache keys", () => {
  it("reuse a grid after a small pan and tell brands apart", () => {
    const a = gridKey("cafeterias", "Starbucks", 5, 41.6141, 0.6247);
    expect(gridKey("cafeterias", " starbucks ", 5, 41.6143, 0.6249)).toBe(a);
    expect(gridKey("cafeterias", "", 5, 41.6141, 0.6247)).not.toBe(a);
    expect(gridKey("cafeterias", "Starbucks", 1, 41.6141, 0.6247)).not.toBe(a);
  });

  it("round points to about 10 m", () => {
    expect(pointKey("gimnasios", "", 41.61401, 0.62471)).toBe(pointKey("gimnasios", "", 41.61399, 0.62469));
  });
});
