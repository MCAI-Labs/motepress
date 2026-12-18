import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, rmSync, writeFileSync, readdirSync, readFileSync, statSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createHash } from "node:crypto";
import { chromium } from "playwright-core";

const dir = mkdtempSync(join(tmpdir(), "studio-test-"));
const cli = (...args) => execFileSync("target/debug/motepress", ["--workspace", dir, ...args]);
function snapshot() {
  return readdirSync(dir, { recursive: true }).sort().map(path => {
    const file = join(dir, path);
    return statSync(file).isFile()
      ? [path, createHash("sha256").update(readFileSync(file)).digest("hex")] : path;
  });
}
let server, browser;
try {
  const article = "examples/paper-letter.md";
  cli("import", article);
  cli("schedule", "plan", article, "--at", "2099-01-06 20:00");
  cli("verify", "schedule", "WX-001", "--article", article, "--after", "5m");
  cli("draft", article, "--theme", "paper-letter", "--mobile");
  const before = snapshot();
  server = spawn("target/debug/motepress-studio", ["--workspace", dir, "--port", "0"],
    { stdio: ["ignore", "pipe", "inherit"] });
  const [banner] = await once(server.stdout, "data", { signal: AbortSignal.timeout(10000) });
  const url = banner.toString().trim().split(" ").pop();
  assert.match(url, /^http:\/\/127\.0\.0\.1:\d+\/$/);
  assert.equal((await fetch(url, {method:"POST"})).status, 405);
  assert.equal((await fetch(url)).headers.get("cache-control"), "no-store");
  browser = await chromium.launch({ channel: "chrome", headless: true });
  for (const width of [390, 1440]) {
    const page = await browser.newPage({ viewport: { width, height: 900 } });
    const errors = [];
    page.on("pageerror", e => errors.push(e.message));
    page.on("response", r => { if (r.status() >= 400) errors.push(r.status()); });
    await page.route("**/*", r => {
      if (r.request().url().startsWith(url)) return r.continue();
      errors.push("external request");
      return r.abort();
    });
    page.setDefaultTimeout(6000);
    await page.goto(url);
    assert.equal(await page.evaluate(() => document.body.scrollWidth), width);
    await page.locator(".primary").click();
    assert.match(await page.locator("[data-info]:visible").innerText(), /2099-01-06 20:05/);
    const night = page.frameLocator("iframe").locator("#night");
    await night.press("Space");
    assert.ok(await night.isChecked());
    const jobFile = join(dir, "verification/WX-001/job.json");
    const original = readFileSync(jobFile);
    const job = JSON.parse(original);
    job.task.title = "Conflict";
    try {
      writeFileSync(jobFile, JSON.stringify(job));
      await page.evaluate(() => refresh());
      assert.match(await page.locator("[data-info]:visible").innerText(), /排期不一致/);
      assert.ok(await night.isChecked());
    } finally {
      writeFileSync(jobFile, original);
    }
    await page.evaluate(() => refresh());
    assert.match(await page.locator("[data-info]:visible").innerText(), /等待验收/);
    await page.locator("#detail [data-close]").click();
    const go = key => page.locator(`nav [data-go=${key}]`).click();
    await go("calendar");
    await page.locator("#today").click();
    assert.equal(await page.locator(".story:visible").count(), 0);
    await go("articles");
    await page.fill("#search", "wx-001");
    assert.equal(await page.locator(".story:visible").count(), 1);
    await page.locator("#refresh").click();
    await page.waitForFunction(() => !busy);
    assert.equal(await page.inputValue("#search"), "wx-001");
    await go("checks");
    await page.check("#only");
    assert.equal(await page.locator("[data-review]:visible").count(), 0);
    await go("media");
    await page.locator(".gallery button").first().click();
    await page.locator("#photo [data-close]").click();
    await go("channels");
    assert.match(await page.locator("[data-pages=channels]").innerText(), /未同步/);
    assert.deepEqual(errors, []);
    await page.close();
  }
  assert.deepEqual(snapshot(), before);
  console.log("Studio desktop, narrow viewport and read-only workspace passed");
} finally {
  server?.kill();
  await browser?.close();
  rmSync(dir, { force: true, recursive: true });
}
