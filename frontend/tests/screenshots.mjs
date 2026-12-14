import { chromium } from "playwright";
import { preview } from "vite";
import assert from "node:assert/strict";
const now = Date.parse("2026-12-14T12:43:14Z") / 1000;
const settings = {
  name: "Petr Procházka",
  ico: "",
  address: "",
  timezone: "Europe/Prague",
  last_customer_id: 1,
};
const customers = ["Studio Orion", "Nadace Maják"].map((name, i) => ({
  name,
  id: i + 1,
  rate: 100000,
  ico: "",
  address: "",
  archived: false,
}));
const timers = customers.map((c, i) => ({
  id: c.id,
  customer_id: c.id,
  customer_name: c.name,
  start: now - [5056, 727][i],
  end: null,
  note: ["Konfigurace serveru", "Konzultace"][i],
  rate: c.rate,
  cancelled: false,
  version: 1,
}));
const entries = [
  {
    ...timers[0],
    customer_name: "MimořádněDlouhýNázev".repeat(7),
    end: now,
    note: "Sjednání termínu konzultace a sepsání podkladů pro přípravný tým. ".repeat(
      12,
    ),
    seconds: 5056,
    minutes: 85,
    amount: 141667,
  },
];
const server = await preview({ preview: { host: "127.0.0.1" } });
const browser = await chromium.launch();
try {
  const page = await browser.newPage({ colorScheme: "light" });
  let initialized = false;
  await page.clock.setFixedTime(now * 1000);
  await page.route("**/api/v1/**", (route) => {
    const path = new URL(route.request().url()).pathname.replace(
      "/api/v1/",
      "",
    );
    if (path === "events") return route.fulfill({ status: 204 });
    if (path === "setup") initialized = true;
    return route.fulfill({
      json: {
        setup: { ok: true },
        status: { now, authenticated: initialized, initialized },
        settings,
        customers,
        timers,
        entries,
        keys: [],
        "reports/monthly": {
          month: "2026-12",
          settings,
          seconds: 123166,
          minutes: 2073,
          amount: 3455000,
          customer: customers[0],
          rows: entries,
        },
      }[path],
    });
  });
  await page.setViewportSize({ width: 360, height: 700 });
  await page.goto(server.resolvedUrls.local[0]);
  const step = async (name) => {
    await page.evaluate(() => document.fonts.ready);
    assert(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
      name,
    );
    await page.getByRole("button", { name, exact: true }).click();
  };
  for (const field of ["token", "password", "confirm"])
    await page.locator('[name="' + field + '"]').fill("example".repeat(3));
  await page.getByRole("checkbox").check();
  await step("Pokračovat");
  await page.locator("[name=name]").fill(settings.name);
  await step("Pokračovat");
  await page.getByRole("checkbox").uncheck();
  await step("Vytvořit úložiště");
  await page.locator(".lit").waitFor();
  await page.evaluate(() => document.fonts.ready);
  for (const [name, width, height] of [
    ["desktop", 1280, 760],
    ["mobile", 390, 844],
  ]) {
    await page.setViewportSize({ width, height });
    await page.screenshot({ path: "screenshots/" + name + ".png" });
  }
  customers[0].name = entries[0].customer_name;
  await page.emulateMedia({ colorScheme: "dark" });
  for (const name of [
    "Historie",
    "Odběratelé",
    "Výkazy",
    "Nastavení",
    "Měření",
  ]) {
    await page
      .locator("nav")
      .getByRole("button", { name, exact: true })
      .click();
    await page.getByRole("heading", { name, exact: true }).waitFor();
    for (const width of [360, 390, 768, 900, 1440]) {
      await page.setViewportSize({ width, height: 844 });
      const size = await page.evaluate(
        () => document.documentElement.scrollWidth,
      );
      assert(size <= width, name + ": " + size + " > " + width);
    }
  }
} finally {
  await browser.close();
  await server.close();
}
