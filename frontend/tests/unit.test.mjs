import test from "node:test";
import assert from "node:assert/strict";
import {
  localClock,
  readRate,
  escapeHTML,
  duration,
  shiftMonth,
} from "../src/domain.ts";

test("zobrazení nesmí přetékat po 24 hodinách", () => {
  assert.equal(duration(123 * 3600 + 301), "123:05:01");
  assert.equal(duration(-3), "00:00:00");
});
test("sazba v Kč na haléře", () => {
  assert.equal(readRate("99,99"), 9999);
  assert.equal(readRate("0.7"), 70);
  for (const bad of ["-1", "1,234", "NaN", "", "0,"])
    assert.throws(() => readRate(bad));
});
test("přelomy měsíců a letní čas", () => {
  const clk = localClock("Europe/Prague");
  assert.equal(shiftMonth("2024-12", 1), "2025-01");
  assert.equal(shiftMonth("2024-01", -1), "2023-12");
  assert.equal(clk.month(Date.parse("2024-03-31T22:00:00Z") / 1000), "2024-04");
  assert.equal(
    clk.parse("2024-03-31T03:00:00") - clk.parse("2024-03-31T01:59:59"),
    1,
  );
  assert.throws(() => clk.parse("2024-03-31T02:05"));
  assert.throws(() => clk.parse("2024-10-27T02:20:10"));
  const first = Date.parse("2024-10-27T00:30:00Z") / 1000;
  for (const instance of [first, first + 3600])
    assert.equal(clk.parse("2024-10-27T02:30", instance), instance);
});
test("hodnoty v textu i atributech", () => {
  assert.equal(escapeHTML('"<test>&'), "&quot;&lt;test&gt;&amp;");
});
