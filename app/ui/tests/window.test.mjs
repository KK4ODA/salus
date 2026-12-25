// Walks through the window as a new person would, with the real core behind it
// and an invented patient. SHOTS=folder also saves a picture of each screen.
import assert from "node:assert/strict";
import { spawn } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { after, before, test as step } from "node:test";

const { chromium } = createRequire(import.meta.url)("playwright");
const axe = readFileSync(createRequire(import.meta.url).resolve("axe-core/axe.min.js"), "utf8");
const root = resolve(import.meta.dirname, "../../..");
const records = join(root, "tests/fixtures/synthetic");
const folder = mkdtempSync(join(tmpdir(), "salus-window-"));
const port = 4700 + (process.pid % 200);
const shots = process.env.SHOTS;
const PASSWORD = "four invented words here";

let server, browser, page;
const complaints = [];

before(async () => {
  server = spawn(join(root, "target/debug/salus-dev"), [join(folder, "app"), join(root, "app/ui/dist"), String(port)]);
  await new Promise((done, fail) => {
    server.stdout.once("data", done);
    server.once("exit", () => fail(new Error("the test server stopped")));
  });
  browser = await chromium.launch();
  page = await browser.newPage({ viewport: { width: 1360, height: 860 }, deviceScaleFactor: shots ? 2 : 1, baseURL: `http://127.0.0.1:${port}` });
  page.setDefaultTimeout(8_000);
  // The invented records are from this time.
  await page.clock.setFixedTime(new Date("2026-12-20T10:00:00"));
  page.on("pageerror", (e) => complaints.push(e.message));
  page.on("console", (m) => m.type() === "error" && complaints.push(m.text()));
  await page.goto(`http://127.0.0.1:${port}`);
});
after(async () => {
  await browser?.close();
  server?.kill();
});

// Each step needs the ones before it.
let broken = false;
const test = (name, job) =>
  step(name, async (t) => {
    if (broken) return t.skip("an earlier step failed");
    broken = true;
    try {
      await job();
    } catch (e) {
      if (shots) await page.screenshot({ path: join(shots, "failed.png") });
      if (complaints.length) console.error(complaints.join("\n"));
      throw e;
    }
    broken = false;
  });

const answer = (...paths) => page.request.post(`/call/test:answer`, { data: paths });
const press = (name, options) => page.getByRole("button", { name, ...options }).click();
const see = (text) => page.getByText(text).first().waitFor();
const go = (name) => page.getByRole("navigation").getByRole("button", { name }).click();

/** Checks a screen in light and dark: contrast, names, roles and overflow. */
async function look(name) {
  await page.evaluate(() => document.fonts.ready);
  for (const colorScheme of ["light", "dark"]) {
    await page.emulateMedia({ colorScheme });
    await page.waitForTimeout(200);
    if (!(await page.evaluate(() => "axe" in window))) await page.evaluate(axe);
    const { violations } = await page.evaluate(() => axe.run({ runOnly: ["wcag2a", "wcag2aa", "wcag21aa", "best-practice"], rules: { region: { enabled: false }, "page-has-heading-one": { enabled: false }, "landmark-one-main": { enabled: false } } }));
    const found = violations.map((v) => `${v.id}: ${v.nodes.map((n) => n.html.slice(0, 120)).join(" | ")}`);
    assert.deepEqual(found, [], `${name}, ${colorScheme}`);
    if (shots) {
      mkdirSync(shots, { recursive: true });
      await page.screenshot({ path: join(shots, `${name}-${colorScheme}.png`) });
    }
  }
  for (const width of [1360, 1000]) {
    await page.setViewportSize({ width, height: 860 });
    const over = await page.evaluate(() => document.documentElement.scrollWidth - innerWidth);
    assert.ok(over <= 0, `${name} is ${over} px too wide at ${width}`);
    if (shots && width === 1000) await page.screenshot({ path: join(shots, `${name}-narrow.png`) });
  }
  await page.setViewportSize({ width: 1360, height: 860 });
  await page.emulateMedia({ colorScheme: "light" });
}

test("asks for the disclaimer first", async () => {
  await see("Before you start");
  const own = readFileSync(join(root, "DISCLAIMER.md"), "utf8").replace(/#/g, "").replace(/\s+/g, " ").trim();
  const shown = (await page.locator(".paper-text").innerText()).replace(/\s+/g, " ").trim();
  assert.equal(shown, own);
  assert.ok(await page.getByRole("button", { name: "Continue" }).isDisabled());
  await look("disclaimer");
  await page.getByLabel("I have read and accept this disclaimer").check();
  await press("Continue");
});

test("creates an archive and checks the recovery key", async () => {
  await see("Create your archive");
  await look("create");
  await page.getByLabel("New password", { exact: true }).fill("short");
  await page.getByLabel("New password again").fill("short");
  await press("Create archive");
  await see("Use at least 12 characters.");
  await page.getByLabel("New password", { exact: true }).fill(PASSWORD);
  await page.getByLabel("New password again").fill(PASSWORD);
  await press("Create archive");
  await see("Write down your recovery key");
  await look("recovery-key");
  const key = (await page.locator(".recovery-key").getAttribute("aria-label")).replace("Recovery key ", "");
  writeFileSync(join(folder, "key"), key);
  await page.getByLabel("Type the key from your paper").fill(key.slice(0, -1) + (key.endsWith("A") ? "B" : "A"));
  await press("Check and open Salus");
  await see(/typing mistake/);
  await page.getByLabel("Type the key from your paper").fill(key.toLowerCase().replaceAll("-", " "));
  await press("Check and open Salus");
  await see("First steps");
  await look("first-steps");
});

test("imports the care team after a review", async () => {
  await go("Care team");
  await look("people-empty");
  await answer(join(records, "My doctors.md"));
  await press("Choose the note");
  await page.getByRole("dialog", { name: "Import from your note" }).waitFor();
  assert.equal(await page.getByLabel("Import Dr. Helen Abara").isChecked(), true);
  await look("people-review");
  await press(/^Import \d/);
  await see("Primary care physician");
  await look("people");
});

test("imports documents into the inbox", async () => {
  const files = readdirSync(records).filter((n) => !n.endsWith(".md"));
  await answer(...files.map((n) => join(records, n)));
  await press("Import", { exact: true });
  await see(`${files.length} documents to look over`);
  await page.locator(".viewer img").waitFor();
  await look("inbox");
  await page.locator(".list").getByText("After-visit summary").click();
  await page.locator(".viewer img[alt*='After-visit']").waitFor();
  assert.ok((await page.locator(".evidence .link").count()) >= 3, "each detail shows where it was read");
  await look("inbox-visit-summary");
});

test("adds a visit from a document, then files it", async () => {
  await page.getByLabel("Visit", { exact: true }).selectOption("+");
  const dialog = page.getByRole("dialog");
  assert.equal(await dialog.getByLabel("Date").inputValue(), "2026-11-19");
  await dialog.getByLabel("Reason").fill("Blood pressure follow-up");
  await look("visit-dialog");
  await dialog.getByRole("button", { name: "Save" }).click();
  await dialog.waitFor({ state: "detached" });
  await page.waitForFunction(() => [...document.querySelectorAll(".about select")].at(-1).selectedOptions[0].text.includes("Osei"));
  await press("File document");
  await see("Filed in the document library.");
  await press(/^File \d+ complete ones/);
  await see(/filed in the document library/);
});

test("finds words inside documents", async () => {
  await page.keyboard.press("Control+k");
  await page.getByLabel("Search everything").fill("sigmoid");
  await page.locator(".hits mark").first().waitFor();
  await look("search");
  await page.keyboard.press("Enter");
  await page.locator(".viewer img[alt*='colonoscopy']").waitFor();
  await look("library-search");
  await press("Text", { exact: true });
  await page.locator(".words mark", { hasText: "sigmoid" }).waitFor();
  await press("Show all");
  await look("library");
});

test("shows visits and the dashboard", async () => {
  await go("Visits");
  await see("Blood pressure follow-up");
  await look("visits");
  await go("Dashboard");
  await see("Recently added");
  await look("dashboard");
});

const given = async () => (await (await page.request.post("/call/test:given", { data: {} })).json()).ok;

test("shows what is open with the primary care physician", async () => {
  await go("Care coordination");
  await see("Summaries without a visit");
  await page.locator(".row", { hasText: "Lindqvist" }).getByRole("button", { name: "Add the visit" }).click();
  await page.locator("tr", { hasText: "Lindqvist" }).waitFor();
  await look("coordination");
  await page.getByRole("button", { name: /Yes, link it/ }).click();
  await see("Result here");
  await answer(join(records, "../later/appointments.ics"));
  await press("Import a calendar file");
  await page.getByRole("dialog").getByText("1 other entry stayed out.").waitFor();
  assert.equal(await page.getByLabel(/^Import Priya Raman, /).isChecked(), false, "a cancelled entry is not proposed");
  await look("calendar-import");
  await press("Import 2 visits");
  await see("Did this visit happen?");
  await page.locator(".row", { hasText: "Raman" }).getByRole("button", { name: "Yes" }).click();
  await page.locator("tr", { hasText: "Raman" }).getByRole("button", { name: "Add your notes" }).click();
  await page.getByLabel("What was discussed").fill("Asked about the slowly rising A1c.");
  await look("after-visit");
  await press("Save");
  await press("All", { exact: true });
  await see("Not yet");
});

test("drafts an update that the person changes and approves", async () => {
  await page.locator("tr", { hasText: "Osei" }).getByRole("button", { name: "Prepare update" }).click();
  const message = page.getByLabel("Message");
  await message.waitFor();
  assert.match(await message.inputValue(), /Increase atorvastatin from 10 mg to 20 mg daily[^]*LDL cholesterol, calculated: 88 mg\/dL/);
  await look("update-review");
  await page.getByLabel(/^Findings and assessment/).click();
  await page.waitForFunction(() => !document.querySelector("textarea").value.includes("echocardiogram"));
  await message.press("Control+End");
  await message.pressSequentially("\n\nThank you.");
  await page.getByLabel(/^Findings and assessment/).click();
  await see("Replace your changes?");
  await press("Cancel");
  await press("Check before approval");
  await see("You approve exactly this text");
  assert.match(await page.locator(".sheet").innerText(), /Thank you\.$/);
  const approve = page.getByRole("button", { name: "Approve message and files" });
  assert.ok(await approve.isDisabled(), "the recipient comes first");
  await press("This recipient is right");
  await see("Confirmed by you");
  await look("update-approve");
  await approve.click();
  await see("Send it yourself");
});

test("hands the update over and records what the person says", async () => {
  await given();
  const text = await page.locator(".sheet").innerText();
  await look("update-send");
  await press("Copy message");
  await see("Copied");
  await press("Open portal");
  assert.deepEqual(await given(), [["copy", text], ["asked", "https://portal.lakeside.example"], ["site", "https://portal.lakeside.example"]]);
  mkdirSync(join(folder, "Dropbox"));
  await answer(join(folder, "Dropbox"));
  await press("Save as pictures");
  await see(/copies outside the archive/);
  await see("This folder may be copied to a cloud service");
  await look("update-handed");
  await go("Dashboard");
  await see(/Did you send the update about/);
  await look("dashboard-updates");
  await press("Answer");
  await press("Remove the copies");
  await page.getByText(/outside the archive$/).waitFor({ state: "detached" });
  assert.equal(readdirSync(join(folder, "Dropbox")).length, 0, "no copy and no folder is left");
  await press("I sent it");
  await page.getByLabel("I expect a reply").check();
  await press("Mark as sent");
  await see("Marked sent by you, 20 Dec 2026");
  await press("Note a reply");
  await page.getByLabel("Your note").fill("Thanks, all noted.");
  await press("Save");
  await see(/Thanks, all noted/);
  await look("update-sent");
  await press("Done");
  await press("Preferences");
  await page.getByLabel("Characters the portal allows").waitFor();
  await look("update-preferences");
  await page.getByLabel("Characters the portal allows").fill("100");
  await press("Save");
  await page.locator("tr", { hasText: "Lindqvist" }).getByRole("button", { name: "Prepare update" }).click();
  await see(/more than the 100 you set/);
  await press("Discard");
  await page.getByRole("dialog").getByRole("button", { name: "Discard" }).click();
  await go("Visits");
  await page.locator(".list button", { hasText: "Osei" }).last().click();
  await see("Marked sent by you, 20 Dec 2026");
  await look("visit-with-update");
  await go("Care team");
  await page.locator(".list button", { hasText: "Abara" }).click();
  await see("Updates marked sent by you");
});

test("backs up, reopens and checks", async () => {
  await go("Backup and archive");
  mkdirSync(join(folder, "Backups"));
  await answer(join(folder, "Backups"));
  await page.locator(".row", { hasText: "Every day" }).getByRole("button", { name: "Choose" }).click();
  await press("Back up now");
  await see(/Backup made, reopened and checked/);
  await see("Tested");
  assert.equal(readdirSync(join(folder, "Backups")).length, 1);
  await look("backups");
});

test("reads a Garmin export and shows the measurements", async () => {
  await go("Health trends");
  await see("No measurements here yet");
  await press("Set up Garmin");
  await see("Account export");
  await look("garmin-first");
  await answer(join(root, "tests/fixtures/later/garmin-export.zip"));
  await press("Choose the ZIP file");
  await see(/^Export read\. [\d,]+ new\.$/);
  await page.getByRole("cell", { name: "Resting heart rate" }).waitFor();
  await go("Health trends");
  await page.getByRole("button", { name: /^Resting heart rate/ }).waitFor();
  assert.ok((await page.locator(".card .mean").first().getAttribute("d")).length > 500);
  // The nine days without the watch are a gap in the line.
  assert.ok((await page.locator(".card .mean").first().getAttribute("d")).split("M").length > 2);
  await look("trends");
  await page.getByRole("button", { name: /^Resting heart rate/ }).click();
  await see("Usual for you");
  await page.locator("dialog .chart svg").hover({ position: { x: 400, y: 100 } });
  await see(/7-day mean [\d.]+ bpm/);
  await look("trend");
  await press("Show table");
  await see("Garmin export");
  await look("trend-table");
  await press("Close");
});

test("compares before and after without a verdict", async () => {
  await press("Mark a day");
  await page.getByLabel("Day", { exact: true }).fill("2026-11-08");
  await page.getByLabel("What").fill("New watch");
  await press("Save");
  await see("Day marked.");
  await press("Before and after");
  await page.getByLabel("Around").selectOption({ label: "8 Nov 2026: New watch (your mark)" });
  await see("does not show that the event caused it");
  await page.getByRole("cell", { name: "Resting heart rate" }).waitFor();
  await look("compare");
  assert.doesNotMatch(await page.locator("main").innerText(), /better|worse|improv|normal|healthy|warning/i);
});

test("fetches new days with a key and says when the key fails", async () => {
  await go("Garmin");
  await press("Connect", { exact: true });
  const dialog = page.getByRole("dialog");
  await dialog.getByLabel("Key", { exact: true }).fill("a-made-up-key-that-ended");
  await look("garmin-connect");
  await dialog.getByRole("button", { name: "Connect" }).click();
  await see("Needs a new key");
  await look("garmin-key");
  await go("Dashboard");
  await see("Garmin needs a new key");
  await go("Garmin");
  await press("Enter a new key");
  await dialog.getByLabel("Key", { exact: true }).fill("made-up-garmin-key-7f3a");
  await dialog.getByLabel("Last day of the key").fill("2027-11-30");
  await dialog.getByRole("button", { name: "Connect" }).click();
  await page.getByText("Working", { exact: true }).waitFor({ timeout: 30_000 });
  // Only the connection knows when the night began.
  await page.getByRole("cell", { name: "Fell asleep" }).waitFor();
  await look("garmin");
  assert.doesNotMatch(await page.content(), /7f3a|Exampletown/);
});

test("explains its protection and changes settings", async () => {
  await go("Privacy and security");
  await see("Not contained");
  await look("privacy");
  await press("Dark");
  await page.waitForFunction(() => document.documentElement.dataset.theme === "dark");
  await press("Windows", { exact: true });
  await press("Problem report");
  await page.locator("pre", { hasText: "Salus report" }).waitFor();
  const report = await page.locator("pre").innerText();
  assert.match(report, /Documents: \d+/);
  assert.doesNotMatch(report, /Abara|Osei|Vale|lipid/i);
  await press("Close");
});

test("locks, empties the window and opens again", async () => {
  await page.keyboard.press("Control+l");
  await see("Salus is locked");
  assert.doesNotMatch(await page.content(), /Abara|Osei|Vale/);
  await look("locked");
  await page.getByLabel("Password").fill("not the password");
  await page.keyboard.press("Enter");
  await see("That password is not right.");
  await page.getByLabel("Password").fill(PASSWORD);
  await page.keyboard.press("Enter");
  await see("Recently added");
});

test("restores the backup on the same PC", async () => {
  await page.keyboard.press("Control+l");
  await press("Restore a backup");
  await answer(join(folder, "Backups", readdirSync(join(folder, "Backups"))[0]));
  await press("Choose backup");
  await see(/set aside, not deleted/);
  await look("restore");
  await page.getByLabel("Password at the time of the backup").fill(PASSWORD);
  await press("Restore", { exact: true });
  await see("Recently added");
});

test("works without a mouse", async () => {
  await page.keyboard.press("Alt+3");
  await see("Document library");
  await page.locator(".list button").first().focus();
  const title = () => page.locator(".list [aria-pressed=true] b").innerText();
  const first = await title();
  await page.keyboard.press("ArrowDown");
  assert.notEqual(await title(), first);
});

test("nothing went wrong along the way", () => assert.deepEqual(complaints, []));
