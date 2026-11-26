import assert from "node:assert/strict";
import { after, before, describe, it } from "node:test";
import { eventually, open, start, stop, text } from "./harness.mjs";

before(start);
after(stop);

const look = (id, name, base = "dark") => ({
  id,
  name,
  author: null,
  builtin: id.startsWith("builtin:"),
  base,
  preview: { bg: "#101010", surface: "#202020", text: "#f0f0f0", accent: "#ff8800" },
});
const provider = (patch = {}) => ({
  id: "openai",
  name: "OpenAI",
  key: "required",
  has_key: false,
  key_url: "https://example.com/keys",
  key_help: "Keys start with sk-.",
  default_model: "small-1",
  base_url: "https://api.example.com/v1",
  base_url_editable: false,
  ...patch,
});

/** Opens the main window on Settings. */
async function settings(options = {}) {
  const w = await open({ label: "main", ...options });
  await w.page.getByRole("button", { name: "Settings", exact: true }).click();
  await eventually(
    () => w.page.locator(".settings").count(),
    (c) => c === 1,
    "settings to show",
  );
  const saved = async () => (await w.mock.calls("settings_update")).at(-1)?.args.settings;
  const toast = w.page.locator(".toast");
  const tab = (name) => w.page.getByRole("tab", { name, exact: true }).click();
  return { ...w, saved, toast, tab, calls: (cmd) => w.mock.calls(cmd) };
}

describe("settings", () => {
  it("switches settings tabs by click and arrow keys", async () => {
    const w = await settings();
    const general = w.page.getByRole("tab", { name: "General", exact: true });
    assert.equal(await general.getAttribute("aria-selected"), "true");
    await general.focus();
    await w.page.keyboard.press("ArrowRight");
    assert.equal(
      await w.page
        .getByRole("tab", { name: "Keyboard", exact: true })
        .getAttribute("aria-selected"),
      "true",
    );
    await w.tab("Data");
    assert.equal(
      await w.page.getByRole("tab", { name: "Data", exact: true }).getAttribute("aria-selected"),
      "true",
    );
    await w.close();
  });

  it("opens the Feedback dialog from the Settings corner and submits to GitHub", async () => {
    const w = await settings();
    await w.page.getByRole("button", { name: "Feedback…" }).click();
    const dialog = w.page.getByRole("dialog", { name: "Send feedback" });
    await eventually(
      () => dialog.count(),
      (n) => n === 1,
      "feedback dialog to open",
    );
    await dialog.getByRole("radio", { name: "Feature idea" }).click();
    await dialog.getByLabel("Summary").fill("Add keyboard focus indicator");
    await dialog.getByLabel("Details").fill("Would make navigation clearer.");
    await dialog.getByRole("button", { name: "Open on GitHub" }).click();
    await eventually(
      async () => (await w.calls("feedback_open")).length,
      (n) => n === 1,
      "feedback_open to be called",
    );
    const args = (await w.calls("feedback_open"))[0].args;
    assert.equal(args.kind, "feature");
    assert.equal(args.title, "Add keyboard focus indicator");
    assert.equal(args.details, "Would make navigation clearer.");
    await w.close();
  });

  it("keeps Settings mounted without reloading when a setting changes", async () => {
    const w = await settings();
    await w.page.evaluate(() => {
      const root = document.querySelector(".settings");
      root.dataset.marker = "same-instance";
    });
    await w.page.getByRole("switch", { name: "Launch at login" }).click();
    await eventually(async () => (await w.saved())?.launch_at_login, Boolean, "setting saved");
    const marker = await w.page.evaluate(
      () => document.querySelector(".settings")?.dataset.marker ?? null,
    );
    assert.equal(marker, "same-instance");
    assert.deepEqual(w.errors, []);
    await w.close();
  });

  it("turns Simple looks on and saves the setting", async () => {
    const w = await settings();
    await w.tab("Appearance");
    assert.equal(await w.page.getByRole("switch", { name: "Translucent glass" }).count(), 0);
    await w.page.getByRole("switch", { name: "Simple looks" }).click();
    await eventually(
      async () => (await w.saved()).simple_looks,
      (on) => on === true,
      "Simple looks to be saved on",
    );
    await w.close();
  });

  it("shows Translucent glass on macOS and applies data-glass", async () => {
    const w = await settings({ os: "macos" });
    await w.tab("Appearance");
    await w.page.getByRole("switch", { name: "Translucent glass" }).click();
    await eventually(
      async () => (await w.saved()).macos_glass,
      (on) => on === true,
      "Translucent glass to be saved on",
    );
    await eventually(
      () => w.page.evaluate(() => document.documentElement.getAttribute("data-glass")),
      (v) => v === "true",
      "data-glass to turn on",
    );
    await w.close();
  });

  it("changes the language at once, in every part of the window", async () => {
    const w = await settings();
    const picker = w.page.getByLabel("Language");
    assert.deepEqual(await picker.locator("option").allTextContents(), [
      "English",
      "Deutsch",
      "Español",
      "हिन्दी",
      "한국어",
      "Tiếng Việt",
    ]);
    await picker.selectOption("vi");
    await text(w.page.locator(".content__title"), "Cài đặt");
    await text(w.page.locator("#s-general"), "Chung");
    await text(w.page.locator(".nav").first(), "Hộp thư");
    assert.equal((await w.saved()).language, "vi");
    await w.page.getByLabel("Ngôn ngữ").selectOption("en");
    await text(w.page.locator(".content__title"), "Settings");
    assert.deepEqual(w.errors, []);
    await w.close();
  });

  it("applies a switch and a choice as they are made", async () => {
    const w = await settings();
    await w.page.getByRole("switch", { name: "Launch at login" }).click();
    await eventually(w.saved, (s) => s?.launch_at_login === true, "switch saved");
    assert.equal(
      await w.page.getByRole("switch", { name: "Launch at login" }).getAttribute("aria-checked"),
      "true",
    );
    await w.tab("Keyboard");
    await w.page
      .getByRole("radiogroup", { name: "Enter key" })
      .getByRole("radio", { name: "Adds a line" })
      .click();
    await eventually(w.saved, (s) => s?.enter_behavior === "newline", "choice saved");
    await w.page
      .getByRole("radiogroup", { name: "Window size" })
      .getByRole("radio", { name: "Standard" })
      .press("ArrowRight");
    await eventually(w.saved, (s) => s?.window_size === "large", "arrow key saved");
    await w.close();
  });

  it("keeps the old value and says why when a change is refused", async () => {
    const w = await settings();
    await w.mock.fail("settings_update", "The settings could not be saved.");
    await w.page.getByRole("switch", { name: "Start minimized" }).click();
    await text(w.toast, "The settings could not be saved.");
    assert.equal(
      await w.page.getByRole("switch", { name: "Start minimized" }).getAttribute("aria-checked"),
      "false",
    );
    await w.close();
  });

  it("moves a window position with the arrow keys", async () => {
    const w = await settings();
    await w.tab("Keyboard");
    const grid = w.page.getByRole("radiogroup", { name: "Capture window position" });
    await grid.getByRole("radio", { name: "Center", exact: true }).press("ArrowUp");
    await eventually(w.saved, (s) => s?.capture_position === "top", "position saved");
    await w.close();
  });

  it("records a shortcut, ignores unusable ones, and restores the default", async () => {
    const w = await settings();
    await w.tab("Keyboard");
    const recorder = w.page.getByRole("button", { name: "Capture shortcut: change" });
    await recorder.click();
    await text(w.page.locator('.recorder[data-recording="true"]'), "Press shortcut…");
    await w.page.keyboard.press("a");
    assert.equal((await w.calls("settings_update")).length, 0, "a bare letter is not a shortcut");
    // In-window navigation keys (like 1 or Ctrl+F) must not leave Settings while recording.
    await w.page.keyboard.press("1");
    assert.equal(await w.page.locator('.recorder[data-recording="true"]').count(), 1);
    // Clicking the recorder again cancels recording cleanly.
    await w.page.locator('.recorder[data-recording="true"]').click();
    assert.equal(await w.page.locator('.recorder[data-recording="true"]').count(), 0);
    await recorder.click();
    await text(w.page.locator('.recorder[data-recording="true"]'), "Press shortcut…");
    // WebKit does not focus a button on click, so the capture must work
    // whatever has focus: drop the focus and record anyway.
    await w.page.evaluate(() => document.activeElement?.blur());
    await w.page.keyboard.press("Control+Alt+KeyK");
    await eventually(w.saved, (s) => s?.capture_shortcut === "Ctrl+Alt+K", "shortcut saved");
    await w.page.getByRole("button", { name: "Restore default" }).first().click();
    await eventually(
      w.saved,
      (s) => s?.capture_shortcut === "CmdOrCtrl+Shift+Space",
      "default back",
    );
    await text(w.page.locator(".status").first(), "Registered and active.");
    await w.close();
  });

  it("exports, imports and backs up, saying what happened", async () => {
    const w = await settings();
    await w.tab("Data");
    await text(w.page.locator(".path"), "/home/me/posthaste.db");
    await text(w.page.locator("#s-data + .row"), "0 notes, 86 KB.");
    await w.page.getByRole("button", { name: "Import…" }).click();
    await text(w.toast.last(), "Imported 2 notes, skipped 1");
    await w.page.getByRole("button", { name: "Back up…" }).click();
    await text(w.toast.last(), "Backup created");
    await w.page.getByRole("button", { name: "Export…" }).click();
    await text(w.toast.last(), "Exported 0 notes");
    assert.equal((await w.calls("data_export"))[0].args.utcOffsetMinutes, 420);
    await w.close();
  });

  it("clears everything only after the word is typed", async () => {
    const w = await settings();
    await w.tab("Data");
    await w.page.getByRole("button", { name: "Clear data…" }).click();
    const dialog = w.page.getByRole("dialog");
    const confirm = dialog.getByRole("button", { name: "Delete everything" });
    assert.equal(await confirm.isDisabled(), true);
    await dialog.getByLabel("Type DELETE to confirm").fill("DELETE");
    await confirm.click();
    await text(w.toast, "All data cleared");
    assert.deepEqual((await w.calls("data_clear"))[0].args, { confirm: "DELETE" });
    await w.close();
  });

  it("checks for updates on request", async () => {
    const w = await settings();
    await w.page.getByRole("button", { name: "Check for updates" }).click();
    await text(w.page.locator("#s-updates ~ .row"), "You're on the latest version.");
    await w.mock.change("store.update = arg", {
      version: "9.9.9",
      current_version: "0.0.0",
      notes: null,
    });
    await w.page.getByRole("button", { name: "Check for updates" }).click();
    await text(w.page.locator("#s-updates ~ .row"), "Posthaste 9.9.9 is ready to install.");
    await w.page.getByRole("button", { name: "Update to 9.9.9" }).click();
    await eventually(
      () => w.calls("update_install"),
      (c) => c.length === 1,
      "install",
    );
    await w.close();
  });
});

describe("AI polish settings", () => {
  const ai = (patch) => ({ ai: { backend: "keychain", providers: [provider(patch)] } });

  it("sets up a provider: key, model and a test", async () => {
    const w = await settings({ store: ai() });
    await w.tab("AI");
    await w.page.getByLabel("Polish with").selectOption("openai");
    await eventually(w.saved, (s) => s?.ai_provider === "openai", "provider saved");
    await text(
      w.page.locator(".ai__about"),
      "Keys start with sk-. Polishing sends the note text to OpenAI.",
    );
    const key = w.page.getByLabel("OpenAI API key");
    await key.fill("sk-secret");
    await key.press("Enter");
    await text(w.page.locator("#s-ai ~ .row").nth(1), "Saved in your system keychain.");
    assert.deepEqual((await w.calls("ai_key_set"))[0].args, {
      provider: "openai",
      key: "sk-secret",
    });
    assert.equal(
      JSON.stringify(await w.calls("settings_update")).includes("sk-secret"),
      false,
      "the key never goes into settings",
    );
    await w.page.getByLabel("OpenAI model").fill("big-2");
    await eventually(w.saved, (s) => s?.ai_models.openai === "big-2", "model saved");
    await w.page.getByRole("button", { name: "Test" }).click();
    await text(w.page.locator(".ai__result"), "It works. It returned: Fixed text.");
    await w.close();
  });

  it("asks the shell about keys again whenever the provider changes", async () => {
    const w = await settings({ store: ai() });
    await w.tab("AI");
    await eventually(
      () => w.calls("ai_providers"),
      (c) => c.length >= 1,
      "first load",
    );
    const before = (await w.calls("ai_providers")).length;
    await w.mock.changeSettings({ ai_provider: "openai" });
    await eventually(
      () => w.calls("ai_providers"),
      (c) => c.length > before,
      "providers asked for again after the change",
    );
    await w.close();
  });

  it("removes a saved key and shows a failed test in the shell's words", async () => {
    const w = await settings({ store: ai({ has_key: true }), settings: { ai_provider: "openai" } });
    await w.tab("AI");
    await w.mock.fail("ai_test", "The key was refused.");
    await w.page.getByRole("button", { name: "Test" }).click();
    await text(w.page.locator(".ai__result"), "The key was refused.");
    await w.page.getByRole("button", { name: "Remove" }).click();
    await eventually(
      () => w.page.getByLabel("OpenAI API key").count(),
      (c) => c === 1,
      "key field back",
    );
    await w.close();
  });

  it("keeps an unknown provider selected instead of turning polish off", async () => {
    const w = await settings({ store: ai(), settings: { ai_provider: "gone" } });
    await w.tab("AI");
    await text(w.page.getByLabel("Polish with"), "gone (not available)");
    assert.equal(await w.page.getByLabel("Polish with").inputValue(), "gone");
    await w.close();
  });
});

describe("looks", () => {
  const looks = () => ({ looks: [look("builtin:ink", "Ink"), look("user:1", "Mine")] });

  it("picks a look by click and by arrow key, and wraps", async () => {
    const w = await settings({ store: looks() });
    await w.tab("Appearance");
    await w.page.getByRole("radio", { name: "Mine" }).click();
    await eventually(w.saved, (s) => s?.look_id === "user:1", "look saved");
    await w.page.getByRole("radio", { name: "Mine" }).press("ArrowRight");
    await eventually(w.saved, (s) => s?.look_id === "builtin:ink", "wrap to the first look");
    await w.page.getByRole("radio", { name: "Ink" }).press("ArrowLeft");
    await eventually(w.saved, (s) => s?.look_id === "user:1", "wrap back to the last look");
    // There is no Plain card and no light/dark control: every install
    // wears a look.
    assert.equal(await w.page.getByRole("radio", { name: "Plain" }).count(), 0);
    // The light/dark/system control is gone; the gallery's own group stays.
    assert.equal(await w.page.getByRole("radiogroup", { name: "Appearance" }).count(), 0);
    await w.close();
  });

  it("shares a look as a code and adds one from a code", async () => {
    const w = await settings({ store: looks(), settings: { look_id: "user:1" } });
    await w.tab("Appearance");
    await w.page.evaluate(() => (navigator.clipboard.writeText = async (t) => (window.copied = t)));
    await w.page.getByRole("button", { name: "Copy share code" }).click();
    await text(w.toast, "Copied share code");
    assert.equal(await w.page.evaluate(() => window.copied), "posthaste-look:2:user:1");

    await w.page.getByRole("button", { name: "Add from code…" }).click();
    const dialog = w.page.getByRole("dialog");
    await dialog.getByLabel("Look code").fill("nonsense");
    await dialog.getByRole("button", { name: "Add look" }).click();
    await text(dialog.getByRole("alert"), "That is not a look code.");
    await dialog.getByLabel("Look code").fill("posthaste-look:2:abc");
    await dialog.getByRole("button", { name: "Add look" }).click();
    await text(w.toast.last(), 'Added "Imported"');
    await eventually(w.saved, (s) => s?.look_id === "user:2", "new look selected");
    await w.close();
  });

  it("tells the receiver to install a look's custom font", async () => {
    const store = looks();
    store.looks[1].font_family = "Fira Code";
    const w = await settings({ store, settings: { look_id: "user:1" } });
    await w.tab("Appearance");
    await w.page.evaluate(() => (navigator.clipboard.writeText = async (t) => (window.copied = t)));
    await w.page.getByRole("button", { name: "Copy share code" }).click();
    await text(
      w.toast,
      "Copied the code. This look uses the font \u201cFira Code\u201d: install it first to see the look as made.",
    );
    await w.close();
  });

  it("copies a bundled look into the editor, previews it, and saves", async () => {
    const w = await settings({ store: looks(), settings: { look_id: "builtin:ink" } });
    await w.tab("Appearance");
    await w.page.getByRole("button", { name: "Make a copy" }).click();
    const dialog = w.page.getByRole("dialog", { name: "New look" });
    assert.equal(await dialog.getByLabel("Name").inputValue(), "Ink copy");
    await text(dialog.getByRole("status"), "Looks good");
    await dialog.getByLabel("Background", { exact: true }).fill("#abc");
    await eventually(
      () => w.page.evaluate(() => document.documentElement.style.getPropertyValue("--bg")),
      (v) => v === "#abc",
      "the window to wear the draft",
    );
    assert.equal(await dialog.getByLabel("Background picker").inputValue(), "#aabbcc");
    await dialog.getByLabel("Background", { exact: true }).fill("blue-ish");
    await text(dialog.getByRole("alert"), "Background is not a colour.");
    assert.equal(await dialog.getByRole("button", { name: "Save" }).isDisabled(), true);
    await dialog.getByLabel("Background", { exact: true }).fill("#123456");
    await text(dialog.getByRole("status"), "Looks good");
    await dialog.getByRole("button", { name: "Save" }).click();
    await text(w.toast, 'Saved "Ink copy"');
    assert.equal((await w.calls("look_save"))[0].args.id, null);
    await w.close();
  });

  it("deletes a look of the user's after asking", async () => {
    const w = await settings({ store: looks(), settings: { look_id: "user:1" } });
    await w.tab("Appearance");
    await w.page.getByRole("button", { name: "Delete", exact: true }).click();
    const dialog = w.page.getByRole("dialog");
    await text(dialog, "Delete “Mine”?");
    await dialog.getByRole("button", { name: "Delete" }).click();
    await eventually(
      () => w.page.getByRole("radio", { name: "Mine" }).count(),
      (c) => c === 0,
      "look gone",
    );
    await w.close();
  });

  it("enables sync, shows a pairing code, pairs a device, forgets after confirming, and refreshes on sync-changed", async () => {
    const w = await settings();
    await w.tab("Devices");
    const devices = w.page.locator('section[aria-labelledby="s-devices"]');

    // Switch calls sync_set_enabled.
    await devices.getByRole("switch", { name: "Sync with my other computers" }).click();
    await eventually(
      async () => (await w.calls("sync_set_enabled")).at(-1)?.args.on,
      (on) => on === true,
      "sync_set_enabled(true)",
    );

    // "Pair a computer" shows the code from sync_pair_offer.
    await devices.getByRole("button", { name: "Pair a computer" }).click();
    await text(devices.locator(".devices__offer .path"), "posthaste-pair:1:TESTCODE123");

    // Pairing with a code calls sync_pair_join and lists the device.
    await devices.getByLabel("Have a code?").fill("posthaste-pair:1:OTHERDEVICE");
    await devices.getByRole("button", { name: "Pair", exact: true }).click();
    await eventually(
      async () => (await w.calls("sync_pair_join")).at(-1)?.args.code,
      (c) => c === "posthaste-pair:1:OTHERDEVICE",
      "sync_pair_join called",
    );
    await text(devices.locator(".devices__list"), "Work laptop");

    // Forget asks first, then calls sync_forget.
    await devices.getByRole("button", { name: "Forget", exact: true }).click();
    const dialog = w.page.getByRole("dialog", { name: "Forget Work laptop?" });
    await text(
      dialog,
      "Forget Work laptop? It stops syncing with this computer. Notes already here stay.",
    );
    await dialog.getByRole("button", { name: "Forget", exact: true }).click();
    await eventually(
      async () => (await w.calls("sync_forget")).at(-1)?.args.id,
      (id) => id === "peer-1",
      "sync_forget called",
    );
    await text(devices, "No paired computers yet.");

    // A sync-changed event refreshes the list.
    await w.page.evaluate(() => {
      window.__mock.store.sync.devices.push({
        id: "peer-9",
        name: "Studio Mac",
        last_sync_at: null,
        online: false,
      });
      window.__mock.emit("sync-changed");
    });
    await text(devices.locator(".devices__list"), "Studio Mac");
    await text(devices.locator(".devices__list"), "Not synced yet");
    assert.deepEqual(w.errors, []);
    await w.close();
  });

  it("discovers nearby computers and pairs with a 6-digit confirmation code", async () => {
    const w = await settings();
    await w.tab("Devices");
    const devices = w.page.locator('section[aria-labelledby="s-devices"]');

    // Enabling sync starts LAN discovery automatically.
    await devices.getByRole("switch", { name: "Sync with my other computers" }).click();
    await eventually(
      async () => (await w.calls("sync_discover_set")).at(-1)?.args.active,
      (on) => on === true,
      "sync_discover_set(true)",
    );
    await text(devices, "Looking for Posthaste on this network");

    // A discovered computer appears with a one-click Pair button.
    await w.page.evaluate(() => {
      window.__mock.store.sync.nearby = [{ id: "lan-1", name: "Office Mac" }];
      window.__mock.emit("sync-changed");
    });
    await text(devices, "Office Mac");
    const nearbyItem = devices.locator(".devices__item", { hasText: "Office Mac" });
    await nearbyItem.getByRole("button", { name: "Pair", exact: true }).click();
    await eventually(
      async () => (await w.calls("sync_pair_nearby")).at(-1)?.args.device_id,
      (id) => id === "lan-1",
      "sync_pair_nearby called",
    );

    // The 6-digit confirmation dialog opens and confirming pairs the device.
    const dialog = w.page.getByRole("dialog", { name: "Pair with Office Mac?" });
    await text(dialog.locator(".devices__sas"), "482 910");
    await dialog.getByRole("button", { name: "Confirm", exact: true }).click();
    await eventually(
      async () => (await w.calls("sync_pair_respond")).at(-1)?.args,
      (a) => a?.id === "pair-1" && a?.accept === true,
      "sync_pair_respond(true)",
    );
    await text(devices, "Last synced");
    assert.deepEqual(w.errors, []);
    await w.close();
  });
});
