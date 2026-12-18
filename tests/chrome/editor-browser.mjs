// Synthetic only. No Chrome account or WeChat credentials.
import { chromium } from "playwright-core";
import { spawn, execFileSync } from "node:child_process";
import { once } from "node:events";
import { mkdtempSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import assert from "node:assert/strict";
const tmp = mkdtempSync(join(tmpdir(), "mp-editor-"));
const live = join(tmp, "live"),
  desk = join(tmp, "desk");
mkdirSync(desk);
let server, browser;
try {
  execFileSync("target/debug/motepress", ["--workspace", live, "import", "examples/paper-letter.md"]);
  const original = join(live, "articles/WX-001.json");
  const bytes = readFileSync(original);
  server = spawn("target/debug/motepress-studio", ["--workspace", live, "--desk", desk, "--port", "0"], {
    stdio: ["ignore", "pipe", "inherit"],
  });
  const [banner] = await once(server.stdout, "data", { signal: AbortSignal.timeout(10000) });
  const url = banner.toString().trim().split(" ").pop();
  assert.match(url, /^http:\/\/127\.0\.0\.1:\d+\/$/);
  const request = { method: "POST", headers: { "Content-Type": "application/json" }, body: '{"op":"list"}' };
  assert.equal((await fetch(url + "edit", request)).status, 403);
  browser = await chromium.launch({ channel: "chrome", headless: true });
  const page = await browser.newPage();
  const errors = [];
  page.setDefaultTimeout(12000);
  page.on("pageerror", (e) => errors.push(e.message));
  page.on("dialog", (d) => d.accept());
  await page.route("**/*", (r) => {
    if (r.request().url().startsWith(url)) return r.continue();
    errors.push("external request");
    return r.abort();
  });
  const tab = (name) => page.click(`[data-tab="${name}"]`);
  const saved = () => page.waitForFunction(() => !dirty && !saving);
  const run = async (name) => {
    const done = page.waitForResponse(
      (r) => r.url() === url + "edit" && r.request().postDataJSON().op === name,
    );
    await page.click(`[data-op="${name}"]`);
    const response = await done;
    assert.equal(response.status(), 200);
    await page.waitForFunction(() => !operating);
    return response.json();
  };
  await page.goto(url);
  await page.click(".compose");
  await page.waitForFunction(() => current === "WX-001");
  const old = await page.inputValue("#body");
  await page.fill("#body", old + "\n\nChange");
  await saved();
  await tab("versions");
  await page.click("#compare");
  await page.waitForFunction(() => document.getElementById("diff").textContent.includes("Change"));
  await page.click("#restore");
  await page.waitForSelector("#body:visible");
  await saved();
  assert.equal(await page.inputValue("#body"), old);
  await page.selectOption("#theme", "terminal-night");
  await page.frameLocator("iframe").locator("article img").first().waitFor();
  await page.click("#dark");
  assert.equal(await page.getAttribute("#dark", "aria-pressed"), "true");
  await tab("draft");
  assert.ok((await run("draft")).html.includes("MotePress"));
  await page.frameLocator("iframe").locator("main img").first().waitFor();
  assert.ok(await page.frameLocator("iframe").locator("#night").isChecked());
  assert.ok(await page.isDisabled('[data-op="wechat"]'));
  await tab("schedule");
  await page.fill("#at", "2099-01-05T20:00");
  await page.check("#notify");
  const plan = (await run("schedule")).plan;
  assert.equal(plan.audience, "all");
  assert.equal(plan.at, "2099-01-05 20:00");
  await tab("channels");
  const cfg = JSON.parse(readFileSync("examples/WX-001.channels.json"));
  for (const key of ["owner", "repo", "lesson", "revision", "site", "summary", "english"])
    await page.fill("#" + key, cfg[key]);
  assert.match((await run("channels")).approval, /^[a-f0-9]{64}$/);
  await page.click("#apply");
  await page.waitForFunction(() =>
    document.getElementById("message").textContent.includes("Activated local"),
  );
  assert.equal(
    JSON.parse(readFileSync(join(desk, "exports/WX-001/channels/WX-001/HEAD.json"))).generation,
    1,
  );
  await page.click("#new");
  await page.fill("#id", "TEST-02");
  await page.fill("#title", "New article");
  await page.fill("#body", "Hello");
  await tab("media");
  await page.setInputFiles("#upload", "examples/diamond.png");
  await page.locator("figure img").first().waitFor();
  await page.getByText("插入", { exact: true }).click();
  await saved();
  assert.match(await page.inputValue("#body"), /img-/);
  await tab("settings");
  await page.selectOption("#delay", "3000");
  await page.click("#preferences");
  await page.waitForFunction(() => document.getElementById("savedPrefs").textContent === "已保存");
  await page.reload();
  await page.waitForFunction(() => current === "TEST-02");
  assert.equal(await page.inputValue("#title"), "New article");
  assert.equal(await page.inputValue("#delay"), "3000");
  for (const width of [360, 390, 1440]) {
    await page.setViewportSize({ width, height: 860 });
    assert.equal(await page.evaluate(() => document.body.scrollWidth), width);
  }
  mkdirSync(join(live, "schedules"));
  writeFileSync(join(live, "schedules/WX-001.schedule.json"), JSON.stringify(plan));
  await page.selectOption("#library", "WX-001");
  await page.waitForFunction(() => current === "WX-001");
  await tab("schedule");
  assert.equal((await run("schedule")).blocked, true);
  assert.deepEqual(readFileSync(original), bytes);
  assert.deepEqual(readdirSync(live).sort(), ["articles", "schedules"]);
  assert.deepEqual(errors, []);
  console.log("Studio editor, recovery, assets, draft, scheduling and local channel checks passed");
} finally {
  await browser?.close();
  server?.kill();
  rmSync(tmp, { recursive: true, force: true });
}
