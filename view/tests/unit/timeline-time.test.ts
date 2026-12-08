import { describe, expect, it } from "vitest";
import { autoProperty, binName, binOf, binsOf, isoTime, timeOfValue } from "../../src/timeline/time.js";

const at = (text: string) => isoTime(text)!;

describe("reading a date", () => {
  it("reads strict ISO 8601 dates and datetimes, with their zone", () => {
    expect(isoTime("2001-02-03")).toBe(Date.UTC(2001, 1, 3));
    expect(isoTime("2001-02-03T04:05")).toBe(Date.UTC(2001, 1, 3, 4, 5));
    expect(isoTime("2001-02-03T04:05:06.7Z")).toBe(Date.UTC(2001, 1, 3, 4, 5, 6, 700));
    expect(isoTime("2001-02-03T04:05:06+02:00")).toBe(Date.UTC(2001, 1, 3, 2, 5, 6));
  });

  it("refuses what is not one: a loose date, a day that is not there, a bare year, a number in a string", () => {
    for (const text of ["2001-2-3", "03/02/2001", "2001-02-30", "2001-13-01", "2001", "20010203", "Feb 3 2001", "2001-02-03 04:05"]) {
      expect(isoTime(text), text).toBeNull();
    }
  });

  it("reads negative years, before year 0 and in order", () => {
    const ides = at("-0044-03-15");
    expect(new Date(ides).getUTCFullYear()).toBe(-44);
    expect(ides).toBeLessThan(at("0000-01-01"));
    expect(at("0000-01-01")).toBeLessThan(at("0001-01-01"));
    expect(at("0099-06-01")).toBeLessThan(at("1999-06-01"));
    expect(new Date(at("+012020-01-01")).getUTCFullYear()).toBe(12020);
  });

  it("reads Dates, and numbers only when asked", () => {
    expect(timeOfValue(new Date(Date.UTC(1999, 0, 1)), false)).toBe(Date.UTC(1999, 0, 1));
    expect(timeOfValue(new Date("not a date"), false)).toBeNull();
    expect(timeOfValue(946684800000, false)).toBeNull();
    expect(timeOfValue(946684800000, true)).toBe(946684800000);
    expect(timeOfValue(null, true)).toBeNull();
  });
});

describe("the auto pick", () => {
  it("skips a numeric property and a string that only sometimes looks like a date", () => {
    const items = [
      { properties: { weight: 1700000000000, note: "2001-01-01", published: "2001-05-01" } },
      { properties: { weight: 1600000000000, note: "soon", published: "2003-05-01" } },
      { properties: { weight: 1500000000000, note: "later", published: null } },
    ];
    expect(autoProperty(items)).toBe("published");
  });

  it("takes a property with 90% dated values, the most dated, then the first by name", () => {
    const tenth = Array.from({ length: 10 }, (_, i) => ({ properties: { b: i === 0 ? "x" : "2001-01-01", a: i < 2 ? "2001-01-01" : undefined } }));
    expect(autoProperty(tenth)).toBe("b");
    expect(autoProperty([{ properties: { z: new Date(0), y: "2001-01-01" } }])).toBe("y");
    expect(autoProperty([{ properties: { count: 3 } }])).toBeNull();
  });
});

describe("the bins", () => {
  it("by day, month or year from the span", () => {
    expect(binsOf(at("2001-01-01"), at("2001-03-01")).unit).toBe("day");
    expect(binsOf(at("2001-01-01"), at("2003-06-01")).unit).toBe("month");
    expect(binsOf(at("1998-01-01"), at("2005-01-01")).unit).toBe("year");
  });

  it("start on the calendar and end past the last time, its edge bins included", () => {
    const bins = binsOf(at("1998-06-15"), at("2004-02-01"));
    expect(bins.edges.map((_, k) => (k < bins.edges.length - 1 ? binName(bins, k) : null)).filter(Boolean)).toEqual([
      "1998",
      "1999",
      "2000",
      "2001",
      "2002",
      "2003",
      "2004",
    ]);
    expect(binOf(bins, at("1998-06-15"))).toBe(0);
    expect(binOf(bins, at("1999-01-01"))).toBe(1);
    expect(binOf(bins, at("1998-12-31T23:59:59.999Z"))).toBe(0);
    expect(binOf(bins, at("2004-02-01"))).toBe(6);
    // A time past the ends falls in the end bins
    expect(binOf(bins, at("1990-01-01"))).toBe(0);
    expect(binOf(bins, at("2090-01-01"))).toBe(6);
  });

  it("hold one bin for a single time, and name days, months and years before year 1", () => {
    const one = binsOf(at("2001-02-03"), at("2001-02-03"));
    expect(one.edges).toHaveLength(2);
    expect(binName(one, 0)).toBe("2001-02-03");
    expect(binName(binsOf(at("2001-01-01"), at("2002-01-01")), 1)).toBe("2001-02");
    expect(binName(binsOf(at("-0044-03-15"), at("0014-08-19")), 0)).toBe("-0044");
  });
});
