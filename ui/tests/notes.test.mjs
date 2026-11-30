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
});
