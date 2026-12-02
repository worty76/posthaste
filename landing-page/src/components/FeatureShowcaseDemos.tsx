"use client";

// Interactive animated showcases for shipped features:
// - Project Notes & Runbooks (v0.8.0-v0.8.2): categories, auto-formatted shell
//   command blocks with one-click Copy, and inline pasted images with lightbox.
// - Floating Focus Pill (v0.7.3-v0.7.5): breathing ring, marquee title, step
//   progress hairline, and one-click completion.
// - Command Palette (v0.7.5): live filterable actions that can switch the page's
//   real look.

import { useEffect, useState } from "react";
import { useSite } from "./SiteState";
import { Keys, SHORTCUTS, useOs } from "./os";

interface RunbookNote {
  id: string;
  project: string;
  category: string;
  title: string;
  intro: string;
  command: string;
  afterCmd: string;
  imageLabel: string;
}

const RUNBOOKS_EN: RunbookNote[] = [
  {
    id: "deploy",
    project: "Posthaste",
    category: "Ops",
    title: "Deploy landing page",
    intro: "Build static export, then sync to mini PC without overwriting live stats:",
    command: "rsync -az --delete --exclude=stats.json out/ minipc:~/sites/posthaste/",
    afterCmd: "Verify the live dashboard right after sync finishes:",
    imageLabel: "deploy-dashboard.png",
  },
  {
    id: "release",
    project: "Posthaste",
    category: "Spec",
    title: "Release verification",
    intro: "Run workspace tests and clippy before tagging a new version:",
    command: "cargo test --workspace && cargo clippy --all-targets -- -D warnings",
    afterCmd: "Confirm all CI checks are green before publishing:",
    imageLabel: "ci-checks-green.png",
  },
  {
    id: "relay",
    project: "Home Server",
    category: "Ops",
    title: "Sync relay logs",
    intro: "Inspect encrypted peer-to-peer relay status when testing across networks:",
    command: "journalctl -u posthaste-relay -n 40 --no-pager",
    afterCmd: "Healthy relay traffic looks like this:",
    imageLabel: "relay-status.png",
  },
];

const RUNBOOKS_VI: RunbookNote[] = [
  {
    id: "deploy",
    project: "Posthaste",
    category: "Ops",
    title: "Triển khai trang web",
    intro: "Build bản tĩnh rồi đồng bộ lên mini PC, giữ nguyên tệp thống kê:",
    command: "rsync -az --delete --exclude=stats.json out/ minipc:~/sites/posthaste/",
    afterCmd: "Kiểm tra lại bảng thống kê ngay sau khi đồng bộ xong:",
    imageLabel: "deploy-dashboard.png",
  },
  {
    id: "release",
    project: "Posthaste",
    category: "Spec",
    title: "Kiểm tra bản phát hành",
    intro: "Chạy toàn bộ kiểm thử và clippy trước khi gắn thẻ phiên bản mới:",
    command: "cargo test --workspace && cargo clippy --all-targets -- -D warnings",
    afterCmd: "Xác nhận tất cả kiểm thử CI đều xanh trước khi phát hành:",
    imageLabel: "ci-checks-green.png",
  },
  {
    id: "relay",
    project: "Home Server",
    category: "Ops",
    title: "Nhật ký đồng bộ P2P",
    intro: "Xem trạng thái máy chuyển tiếp khi kiểm thử giữa hai mạng khác nhau:",
    command: "journalctl -u posthaste-relay -n 40 --no-pager",
    afterCmd: "Lưu lượng chuyển tiếp ổn định sẽ hiển thị như ảnh dưới:",
    imageLabel: "relay-status.png",
  },
];

const PROJECTS_DEMO = [
  { name: "Posthaste", count: 2, active: true },
  { name: "Home Server", count: 1, active: false },
  { name: "Client API", count: 4, active: false },
];

type RunbookStage = 0 | 1 | 2;

export function RunbooksDemo() {
  const { lang } = useSite();
  const os = useOs() ?? "mac";
  const notes = lang === "vi" ? RUNBOOKS_VI : RUNBOOKS_EN;
  const [stage, setStage] = useState<RunbookStage>(2);
  const [selectedCat, setSelectedCat] = useState<string>("All");
  const [activeNoteId, setActiveNoteId] = useState<string>("deploy");
  const [copied, setCopied] = useState(false);
  const [lightboxOpen, setLightboxOpen] = useState(false);
  const [paused, setPaused] = useState(false);

  const note = notes.find((n) => n.id === activeNoteId) ?? notes[0]!;
  const categories = ["All", "Ops", "Spec"];
  const visibleNotes =
    selectedCat === "All" ? notes : notes.filter((n) => n.category === selectedCat);

  const stages =
    lang === "vi"
      ? [
          { id: 0 as const, num: "1", label: "Chọn dự án" },
          { id: 1 as const, num: "2", label: "Lọc ghi chú" },
          { id: 2 as const, num: "3", label: "Viết runbook" },
        ]
      : [
          { id: 0 as const, num: "1", label: "Pick project" },
          { id: 1 as const, num: "2", label: "Filter notes" },
          { id: 2 as const, num: "3", label: "Write runbook" },
        ];

  useEffect(() => {
    setCopied(false);
    setLightboxOpen(false);
  }, [activeNoteId, stage]);

  // Smoothly walk through the 3 floating-window stages until the visitor interacts.
  useEffect(() => {
    if (paused) return;
    if (
      typeof window !== "undefined" &&
      window.matchMedia("(prefers-reduced-motion: reduce)").matches
    ) {
      return;
    }
    const id = window.setInterval(() => {
      setStage((s) => ((s + 1) % 3) as RunbookStage);
    }, 4500);
    return () => window.clearInterval(id);
  }, [paused]);

  const onCopy = () => {
    setPaused(true);
    if (typeof navigator !== "undefined" && navigator.clipboard) {
      navigator.clipboard.writeText(note.command).catch(() => {});
    }
    setCopied(true);
    window.setTimeout(() => setCopied(false), 1600);
  };

  return (
    <div
      className="mini rb-showcase"
      onMouseEnter={() => setPaused(true)}
      onMouseLeave={() => setPaused(false)}
    >
      {/* 3-stage interactive stepper showing the exact app flow */}
      <div className="rb-steps" role="tablist" aria-label="Project Notes workflow steps">
        <span className="rb-steps__key">
          <Keys keys={SHORTCUTS[os].notes} />
        </span>
        {stages.map((s) => (
          <button
            key={s.id}
            type="button"
            role="tab"
            aria-selected={stage === s.id}
            className="rb-step"
            onClick={() => {
              setPaused(true);
              setStage(s.id);
            }}
          >
            <span className="rb-step__num">{s.num}</span>
            <span>{s.label}</span>
          </button>
        ))}
      </div>

      {/* Floating Project Notes panel: compact on Stage 1, expands smoothly on Stages 2 & 3 */}
      <div className="rb-window" data-compact={stage === 0}>
        {stage === 0 && (
          <div className="rb-stage" key="stage-projects">
            <div className="rb-win-bar">
              <span className="rb-win-crumb">
                <span className="runbook-demo__dot" aria-hidden="true" />
                <strong>{lang === "vi" ? "Ghi chú dự án" : "Project Notes"}</strong>
              </span>
              <span className="rb-win-hint">
                {lang === "vi" ? "Cửa sổ thu gọn" : "Compact picker"}
              </span>
            </div>
            <div className="rb-search">{lang === "vi" ? "Tìm dự án…" : "Search projects…"}</div>
            <ul className="rb-list">
              {PROJECTS_DEMO.map((p) => (
                <li key={p.name}>
                  <button
                    type="button"
                    className="rb-row"
                    data-highlight={p.active}
                    onClick={() => {
                      setPaused(true);
                      setStage(1);
                    }}
                  >
                    <span className="rb-row__left">
                      <span className="runbook-demo__dot" aria-hidden="true" />
                      <strong>{p.name}</strong>
                    </span>
                    <span className="rb-row__meta">
                      {p.count} {lang === "vi" ? "ghi chú" : p.count === 1 ? "note" : "notes"} →
                    </span>
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}

        {stage === 1 && (
          <div className="rb-stage" key="stage-notes">
            <div className="rb-win-bar">
              <button
                type="button"
                className="rb-back"
                onClick={() => {
                  setPaused(true);
                  setStage(0);
                }}
              >
                ← {lang === "vi" ? "Dự án" : "Projects"} / <strong>Posthaste</strong>
              </button>
              <span className="rb-new-btn">
                + {lang === "vi" ? "Mới" : "New"} <Keys keys={[os === "mac" ? "⌘" : "Ctrl", "N"]} />
              </span>
            </div>
            <div className="rb-cats">
              {categories.map((cat) => (
                <button
                  key={cat}
                  type="button"
                  className="runbook-demo__cat"
                  aria-selected={selectedCat === cat}
                  onClick={() => {
                    setPaused(true);
                    setSelectedCat(cat);
                  }}
                >
                  {cat === "All" && lang === "vi" ? "Tất cả" : cat}
                </button>
              ))}
            </div>
            <ul className="rb-list">
              {visibleNotes.map((n) => (
                <li key={n.id}>
                  <button
                    type="button"
                    className="rb-row"
                    data-highlight={n.id === activeNoteId}
                    onClick={() => {
                      setPaused(true);
                      setActiveNoteId(n.id);
                      setStage(2);
                    }}
                  >
                    <span className="rb-row__left">
                      <span className="runbook-demo__badge">{n.category}</span>
                      <strong>{n.title}</strong>
                    </span>
                    <span className="rb-row__meta">Enter →</span>
                  </button>
                </li>
              ))}
            </ul>
          </div>
        )}

        {stage === 2 && (
          <div className="rb-stage rb-editor" key={`stage-editor-${note.id}`}>
            <div className="rb-win-bar">
              <button
                type="button"
                className="rb-back"
                onClick={() => {
                  setPaused(true);
                  setStage(1);
                }}
              >
                ← <strong>{note.project}</strong>
              </button>
              <div className="rb-editor__pills">
                <span className="runbook-demo__badge">{note.category}</span>
                <span className="rb-saved">{lang === "vi" ? "Đã lưu ✓" : "Saved ✓"}</span>
              </div>
            </div>

            <div className="rb-doc">
              <h4 className="rb-doc__title">{note.title}</h4>
              <p className="rb-doc__p">{note.intro}</p>

              {/* Inline auto-formatted shell command block */}
              <div className="runbook-cmd" data-copied={copied}>
                <div className="runbook-cmd__head">
                  <span className="runbook-cmd__lang">
                    <span className="runbook-cmd__pulse" aria-hidden="true" />
                    shell · {lang === "vi" ? "tự định dạng khi dán" : "auto-formatted on paste"}
                  </span>
                  <button type="button" className="runbook-cmd__copy" onClick={onCopy}>
                    {copied
                      ? lang === "vi"
                        ? "Đã chép ✓"
                        : "Copied ✓"
                      : lang === "vi"
                        ? "Sao chép"
                        : "Copy"}
                  </button>
                </div>
                <pre className="runbook-cmd__code">
                  <code>{note.command}</code>
                </pre>
              </div>

              <p className="rb-doc__p">{note.afterCmd}</p>

              {/* Inline pasted screenshot sitting right between paragraphs */}
              <button
                type="button"
                className="rb-inline-img"
                onClick={() => {
                  setPaused(true);
                  setLightboxOpen(true);
                }}
              >
                <div className="rb-inline-img__art" aria-hidden="true">
                  <div className="rb-chart">
                    <span style={{ height: "42%" }} />
                    <span style={{ height: "68%" }} />
                    <span style={{ height: "54%" }} />
                    <span style={{ height: "86%" }} />
                    <span style={{ height: "100%" }} />
                  </div>
                  <div className="rb-inline-img__caption">
                    <span className="rb-inline-img__pill">
                      {os === "mac" ? "⌘V" : "Ctrl+V"}{" "}
                      {lang === "vi" ? "dán ảnh trực tiếp" : "pasted inline"}
                    </span>
                    <span className="rb-inline-img__file">{note.imageLabel}</span>
                    <span className="rb-inline-img__zoom">
                      {lang === "vi" ? "Bấm để mở trình xem ảnh ↗" : "Click to open lightbox ↗"}
                    </span>
                  </div>
                </div>
              </button>
            </div>

            {lightboxOpen && (
              <div className="rb-lightbox" role="dialog" aria-label="In-app image lightbox preview">
                <div className="rb-lightbox__head">
                  <span>{note.imageLabel}</span>
                  <button
                    type="button"
                    className="runbook-cmd__copy"
                    onClick={() => setLightboxOpen(false)}
                  >
                    {lang === "vi" ? "Đóng (Esc)" : "Close (Esc)"}
                  </button>
                </div>
                <div className="rb-lightbox__body">
                  <div className="rb-chart rb-chart--lg" aria-hidden="true">
                    <span style={{ height: "42%" }} />
                    <span style={{ height: "68%" }} />
                    <span style={{ height: "54%" }} />
                    <span style={{ height: "86%" }} />
                    <span style={{ height: "100%" }} />
                  </div>
                  <span className="rb-lightbox__hint">
                    {lang === "vi"
                      ? "Phóng to bằng +/− · Kéo để di chuyển · Đóng bằng Esc"
                      : "Zoom with +/− · Drag to pan · Press Esc to close"}
                  </span>
                </div>
              </div>
            )}
          </div>
        )}
      </div>
    </div>
  );
}

export function FocusPillDemo() {
  const { lang } = useSite();
  const [stepsDone, setStepsDone] = useState(2);
  const [completed, setCompleted] = useState(false);
  const totalSteps = 3;
  const pct = completed ? 100 : Math.round((stepsDone / totalSteps) * 100);

  const title =
    lang === "vi"
      ? "Hoàn thiện bản phát hành Posthaste 0.8.2 và kiểm tra đồng bộ ảnh"
      : "Ship Posthaste 0.8.2 release notes and verify inline image sync";

  return (
    <div className="mini focus-demo">
      <div className="focus-pill" data-done={completed}>
        <span className="focus-pill__ring" aria-hidden="true" />
        <div className="focus-pill__track" aria-label={title}>
          <span className="focus-pill__marquee">
            <span>{title}</span>
            <span aria-hidden="true">{title}</span>
          </span>
        </div>
        <span className="focus-pill__count">{completed ? "✓" : `${stepsDone}/${totalSteps}`}</span>
        <button
          type="button"
          className="focus-pill__btn"
          aria-label={completed ? "Reset focus pill" : "Complete note"}
          onClick={() => setCompleted((c) => !c)}
        >
          {completed ? "↺" : "✓"}
        </button>
        <span className="focus-pill__progress" style={{ width: `${pct}%` }} aria-hidden="true" />
      </div>

      <div className="focus-demo__controls">
        <button
          type="button"
          className="btn btn--small"
          onClick={() => {
            setCompleted(false);
            setStepsDone((s) => (s >= totalSteps ? 1 : s + 1));
          }}
        >
          {lang === "vi" ? "Tích thêm bước" : "Tick a step"}
        </button>
        <span className="quiet">
          <Keys keys={["F"]} /> {lang === "vi" ? "để ghim" : "to focus"}
        </span>
      </div>
    </div>
  );
}

interface PaletteItem {
  id: string;
  label: string;
  hint: string;
  lookId?: string;
}

const PALETTE_EN: PaletteItem[] = [
  { id: "grape", label: "Look: Midnight Grape", hint: "Theme", lookId: "midnight-grape" },
  { id: "strawberry", label: "Look: Strawberry Milk", hint: "Theme", lookId: "strawberry-milk" },
  { id: "blueberry", label: "Look: Blueberry", hint: "Theme", lookId: "blueberry" },
  { id: "matcha", label: "Look: Matcha", hint: "Theme", lookId: "matcha" },
  { id: "notes", label: "Open Project Notes", hint: "⌘⌃O" },
];

const PALETTE_VI: PaletteItem[] = [
  { id: "grape", label: "Giao diện: Midnight Grape", hint: "Màu", lookId: "midnight-grape" },
  { id: "strawberry", label: "Giao diện: Strawberry Milk", hint: "Màu", lookId: "strawberry-milk" },
  { id: "blueberry", label: "Giao diện: Blueberry", hint: "Màu", lookId: "blueberry" },
  { id: "matcha", label: "Giao diện: Matcha", hint: "Màu", lookId: "matcha" },
  { id: "notes", label: "Mở Ghi chú dự án", hint: "⌘⌃O" },
];

export function CommandPaletteDemo() {
  const { lang, setLook, lookId } = useSite();
  const os = useOs();
  const [query, setQuery] = useState("");
  const [picked, setPicked] = useState<string | null>(null);
  const items = lang === "vi" ? PALETTE_VI : PALETTE_EN;
  const filtered = items.filter((item) => item.label.toLowerCase().includes(query.toLowerCase()));

  return (
    <div className="mini palette-demo">
      <div className="palette-demo__box">
        <div className="palette-demo__input-row">
          <Keys keys={[os === "mac" || os === null ? "⌘" : "Ctrl", "K"]} />
          <input
            type="text"
            className="palette-demo__input"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder={lang === "vi" ? "Tìm lệnh hoặc giao diện…" : "Jump to look or action…"}
            aria-label={lang === "vi" ? "Tìm trong bảng lệnh" : "Filter command palette"}
          />
        </div>
        <ul className="palette-demo__list">
          {filtered.slice(0, 4).map((item) => {
            const isCurrentLook = item.lookId && item.lookId === lookId;
            return (
              <li key={item.id}>
                <button
                  type="button"
                  className="palette-demo__item"
                  data-active={isCurrentLook || picked === item.id}
                  onClick={() => {
                    if (item.lookId) {
                      setLook(item.lookId);
                    }
                    setPicked(item.id);
                  }}
                >
                  <span>{item.label}</span>
                  <span className="palette-demo__hint">
                    {isCurrentLook ? (lang === "vi" ? "Đang dùng" : "Active") : item.hint}
                  </span>
                </button>
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );
}
