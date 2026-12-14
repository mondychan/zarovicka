import { test, expect } from "@playwright/test";
import { randomUUID } from "node:crypto";
import { execFileSync, spawn } from "node:child_process";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { resolve, join } from "node:path";
import { once } from "node:events";
import { createServer } from "node:net";

const exe =
  process.env.ZAROVICKA_BIN ||
  resolve(
    "../backend/target/debug/zarovicka" +
      (process.platform === "win32" ? ".exe" : ""),
  );
let endpoint = process.env.BASE_URL;
let token = process.env.SETUP_TOKEN;
let root, server;
test.beforeAll(async ({ request }) => {
  if (process.env.BASE_URL) {
    if (!token) throw Error("SETUP_TOKEN is required with BASE_URL");
    return;
  }
  root = mkdtempSync(join(tmpdir(), "zarovicka-e2e-"));
  const listener = createServer().listen(0, "127.0.0.1");
  await once(listener, "listening");
  const address = "127.0.0.1:" + listener.address().port;
  endpoint = "http://" + address;
  listener.close();
  await once(listener, "close");
  const env = { ...process.env, ZAROVICKA_DATA: root, ZAROVICKA_BIND: address };
  token = execFileSync(exe, ["setup-token"], { env, encoding: "utf8" }).trim();
  server = spawn(exe, ["serve"], { env, stdio: "inherit" });
  await expect
    .poll(async () => {
      try {
        return (await request.get(endpoint + "/health")).ok();
      } catch {
        return false;
      }
    })
    .toBe(true);
});
test.afterAll(async () => {
  if (server?.pid && server.exitCode === null) {
    const done = once(server, "exit");
    server.kill();
    await done;
  }
  if (root) rmSync(root, { recursive: true, force: true, maxRetries: 3 });
});
test("české rozhraní od nastavení po výkaz", async ({ page }) => {
  test.setTimeout(60000);
  const errors = [];
  page.on("pageerror", (err) => errors.push(String(err)));
  const secret = randomUUID();
  const button = (name) => page.getByRole("button", { name, exact: true });
  const field = (name) => page.locator('[name="' + name + '"]:visible');
  const click = (name) => button(name).click();
  const nav = (name) =>
    page.locator("nav").getByRole("button", { name, exact: true }).click();
  const fits = async () =>
    expect(
      await page.evaluate(
        () => document.documentElement.scrollWidth <= innerWidth,
      ),
    ).toBeTruthy();
  await page.goto(endpoint);
  await field("token").fill(token);
  await field("password").fill(secret);
  await field("confirm").fill(secret);
  await page.getByRole("checkbox").check();
  await click("Pokračovat");
  await field("name").fill("Testovací kontraktor");
  await click("Pokračovat");
  await field("first_name").fill("Slunečnice s.r.o.");
  await field("first_rate").fill("1250,50");
  await click("Vytvořit úložiště");
  await page.locator("#scratch").fill("Plánování nové pobočky");
  await click("Rozsvítit a začít práci");
  await expect(page.locator(".active")).toHaveCount(1);
  await click("Přidat odběratele");
  await field("name").fill("Nadace Maják");
  await field("rate").fill("750");
  await click("Uložit");
  await expect(page.locator("#pick option:checked")).toHaveText("Nadace Maják");
  await page.locator("#scratch").fill("Konzultace");
  await click("Rozsvítit a začít práci");
  await expect(page.locator(".active")).toHaveCount(2);
  await expect(page.locator(".elapsed")).not.toHaveText("00:00:00");
  for (const width of [360, 390, 768, 1440]) {
    await page.setViewportSize({ width, height: 900 });
    await fits();
  }
  await click("Zhasnout a ukončit práci");
  await page.locator("dialog textarea").fill("Konzultace a zápis");
  await click("Uložit");
  await expect(page.locator("dialog")).not.toBeVisible();
  await nav("Výkazy");
  await expect(page.locator("tbody")).toContainText("Konzultace a zápis");
  await page.getByRole("checkbox").uncheck();
  await expect(page.locator("th")).toHaveCount(4);
  const download = page.waitForEvent("download");
  await page.getByText("CSV", { exact: true }).click();
  expect((await download).suggestedFilename()).toContain(".csv");
  await nav("Historie");
  await click("Upravit práci");
  await page.locator("dialog textarea").fill("Opraveno");
  await click("Uložit");
  await expect(page.locator(".history")).toContainText("Opraveno");
  await click("Historie změn");
  await expect(page.locator("dialog")).toContainText("Konzultace a zápis");
  await page.keyboard.press("Escape");
  await nav("Nastavení");
  await click("Nový klíč");
  await page.locator("dialog [name=name]").fill("Kontrola klíčů");
  await page.locator("dialog [value=read]").check();
  await click("Vytvořit");
  await expect(page.locator("#secret")).toBeVisible();
  await page.keyboard.press("Escape");
  await expect(page.locator("dialog")).not.toBeVisible();
  await expect(page.locator("body")).not.toHaveAttribute("aria-busy", "true");
  await click("Zrušit klíč");
  await page.locator("dialog [type=submit]").click();
  await expect(page.locator("dialog")).not.toBeVisible();
  await click("Zamknout");
  await expect(page.getByText("Kontrola klíčů")).toHaveCount(0);
  await field("password").fill(secret);
  await click("Odemknout");
  await expect(page.locator("#pick option:checked")).toHaveText("Nadace Maják");
  await expect(page.locator(".active")).toHaveCount(1);
  expect(errors).toEqual([]);
});
