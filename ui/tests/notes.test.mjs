import assert from "node:assert/strict";
import { after, before, describe, it } from "node:test";
import { eventually, open, start, stop, text } from "./harness.mjs";

before(start);
after(stop);

describe("floating project notes window", () => {
  it("starts on project picker when no last note, drills into project notes, creates a note, and saves on Esc", async () => {
    const w = await open({
      label: "notes",
      os: "macos",
      store: {
        projects: [
          { name: "Posthaste", archived: false, color: "amber" },
          { name: "Hibi", archived: false, color: "green" },
        ],
        pages: [
          {
            id: "p1",
            title: "Deploy commands",
            body: "rsync out/ minipc",
            project: "Posthaste",
            pinned_at: null,
            created_at: 1000,
            updated_at: 2000,
          },
          {
            id: "p2",
            title: "Hibi schema",
            body: "Postgres 17 tables",
            project: "Hibi",
            category: "Spec",
            pinned_at: null,
            created_at: 1500,
            updated_at: 2500,
          },
          {
            id: "p3",
            title: "Hibi deploy",
            body: "cloudflared tunnel",
            project: "Hibi",
            category: "Ops",
            pinned_at: null,
            created_at: 1600,
            updated_at: 2600,
          },
        ],
        lastPageId: null,
      },
    });

    // Step 1: Project picker shows projects and filters by search.
    await text(w.page.locator(".notes-win__scroll"), "Posthaste");
    await w.page.locator(".notes-win__search-input").fill("Hibi");
    assert.equal(await w.page.locator(".notes-win__row").count(), 1);
    await w.page.keyboard.press("Enter");

    // Step 2: Notes inside Hibi show category badges and filter pills.
    await text(w.page.locator(".notes-win__scroll"), "Hibi schema");
    await w.page.locator(".notes-win__cats").getByRole("tab", { name: "Spec" }).click();
    assert.equal(await w.page.locator(".notes-win__row").count(), 1);
    await text(w.page.locator(".notes-win__scroll"), "Hibi schema");

    // Creating a new note while filtered to "Spec" inherits project + category.
    await w.page.locator(".notes-win__bar").getByRole("button", { name: "New note" }).click();
    await eventually(
      async () => (await w.mock.calls("page_create")).at(-1)?.args,
      (a) => a?.project === "Hibi" && a?.category === "Spec",
      "page_create in Hibi / Spec",
    );

    // Step 3: Distraction-free editor saves title, category, and body on Esc.
    await w.page.locator(".notes-win__title").fill("Launch plan");
    await w.page.locator(".notes-win__cat-input").fill("Release");
    await w.page.locator(".notes-win__body").fill("Ship hibi.worty.id.vn");
    await w.page.keyboard.press("Escape");

    await eventually(
      async () => (await w.mock.calls("page_update")).at(-1)?.args,
      (a) =>
        a?.title === "Launch plan" &&
        a?.category === "Release" &&
        a?.body === "Ship hibi.worty.id.vn",
      "page_update flushed on Esc",
    );
    await eventually(
      async () => (await w.mock.calls("notes_dismiss")).length,
      (n) => n >= 1,
      "notes_dismiss called",
    );
    assert.deepEqual(w.errors, []);
    await w.close();
  });

  it("opens directly to the last closed note when lastPageId is set", async () => {
    const w = await open({
      label: "notes",
      os: "macos",
      store: {
        projects: [{ name: "Posthaste", archived: false, color: "amber" }],
        pages: [
          {
            id: "p1",
            title: "Deploy commands",
            body: "rsync out/ minipc",
            project: "Posthaste",
            pinned_at: null,
            created_at: 1000,
            updated_at: 2000,
          },
        ],
        lastPageId: "p1",
      },
    });

    await eventually(
      () => w.page.locator(".notes-win__title").inputValue(),
      (v) => v === "Deploy commands",
      "restored last page title",
    );
    assert.equal(await w.page.locator(".notes-win__body").inputValue(), "rsync out/ minipc");
    assert.deepEqual(w.errors, []);
    await w.close();
  });

  it("pastes an image directly into a project note and opens it in the in-app lightbox", async () => {
    const w = await open({
      label: "notes",
      os: "macos",
      store: {
        projects: [{ name: "Posthaste", archived: false, color: "amber" }],
        pages: [
          {
            id: "p1",
            title: "Design shots",
            body: "Updated layout",
            project: "Posthaste",
            pinned_at: null,
            created_at: 1000,
            updated_at: 2000,
          },
        ],
        lastPageId: "p1",
      },
    });

    await eventually(
      () => w.page.locator(".notes-win__title").inputValue(),
      (v) => v === "Design shots",
      "editor loaded",
    );

    // Dispatch a synthetic paste event carrying a valid 1x1 PNG image.
    await w.page.evaluate(() => {
      const b64 =
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8BQDwAEhQGAhKmMIQAAAABJRU5ErkJggg==";
      const bin = atob(b64);
      const png = Uint8Array.from(bin, (c) => c.charCodeAt(0));
      const file = new File([png], "shot.png", { type: "image/png" });
      const dt = new DataTransfer();
      dt.items.add(file);
      const ev = new ClipboardEvent("paste", {
        clipboardData: dt,
        bubbles: true,
        cancelable: true,
      });
      window.dispatchEvent(ev);
    });

    await eventually(
      () => w.page.locator(".notes-win__inline-img").count(),
      (n) => n === 1,
      "pasted image rendered inline inside note content",
    );
    assert.equal((await w.mock.calls("page_image_add_bytes")).length, 1);

    // Click inline image -> opens in-app lightbox.
    await w.page.locator(".notes-win__inline-img-btn").click();
    await eventually(
      () => w.page.locator(".lightbox__img").count(),
      (n) => n === 1,
      "lightbox opened",
    );

    // Esc closes the lightbox without dismissing the Notes window.
    await w.page.keyboard.press("Escape");
    await eventually(
      () => w.page.locator(".lightbox").count(),
      (n) => n === 0,
      "lightbox closed on Escape",
    );
    assert.equal((await w.mock.calls("notes_dismiss")).length, 0);

    // Remove button deletes the inline image.
    await w.page.locator(".notes-win__img-remove").click({ force: true });
    await eventually(
      () => w.page.locator(".notes-win__inline-img").count(),
      (n) => n === 0,
      "image removed",
    );
    assert.equal((await w.mock.calls("page_image_remove")).length, 1);
    assert.deepEqual(w.errors, []);
    await w.close();
  });

  it("auto-formats pasted shell commands into an inline copyable command block", async () => {
    const w = await open({
      label: "notes",
      os: "macos",
      store: {
        projects: [{ name: "Posthaste", archived: false, color: "amber" }],
        pages: [
          {
            id: "p1",
            title: "Deploy",
            body: "Run this:",
            project: "Posthaste",
            pinned_at: null,
            created_at: 1000,
            updated_at: 2000,
          },
        ],
        lastPageId: "p1",
      },
    });

    await eventually(
      () => w.page.locator(".notes-win__title").inputValue(),
      (v) => v === "Deploy",
      "editor loaded",
    );

    const body = w.page.locator(".notes-win__body").first();
    await body.focus();
    await body.evaluate((el) => {
      const dt = new DataTransfer();
      dt.setData("text/plain", "rsync -az --delete out/ datle@datle-minipc:sites/posthaste/");
      const ev = new ClipboardEvent("paste", {
        clipboardData: dt,
        bubbles: true,
        cancelable: true,
      });
      el.dispatchEvent(ev);
    });

    await eventually(
      () => w.page.locator(".notes-win__code").count(),
      (n) => n === 1,
      "command block rendered",
    );
    assert.equal(
      await w.page.locator(".notes-win__code-input").inputValue(),
      "rsync -az --delete out/ datle@datle-minipc:sites/posthaste/",
    );

    await w.page.locator(".notes-win__code-copy").click();
    await eventually(
      () => w.page.locator(".notes-win__code-copy").textContent(),
      (t) => t?.trim() === "Copied",
      "copy button flashed Copied",
    );

    await w.page.keyboard.press("Escape");
    await eventually(
      async () => (await w.mock.calls("page_update")).at(-1)?.args?.body ?? "",
      (b) => b.includes("```sh\nrsync -az --delete out/ datle@datle-minipc:sites/posthaste/\n```"),
      "saved fenced command block",
    );
    assert.deepEqual(w.errors, []);
    await w.close();
  });
});
