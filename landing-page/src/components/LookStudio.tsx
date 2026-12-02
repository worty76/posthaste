"use client";

// Interactive Look Studio: customize Posthaste's 4 colors and corner shape
// with a live miniature preview of the actual app (Capture bar, Today list,
// and Focus pill), live WCAG contrast check, and a real share code that
// pastes directly into Settings -> Appearance -> Add from code.

import { useEffect, useMemo, useState } from "react";
import { useSite } from "./SiteState";
import { LOOKS, lookById, type Look, type Shape } from "@/lib/looks";
import { contrast, luminance, parseHex, toHex } from "@/lib/contrast";
import { ACCENT_FILL_MIN, TEXT_CONTRAST_MIN } from "@/lib/derive";
import { encodeLookCode } from "@/lib/share-code";

type Colors = Look["colors"];

const COLOR_FIELDS: { key: keyof Colors; en: string; vi: string }[] = [
  { key: "bg", en: "Background", vi: "Nền" },
  { key: "surface", en: "Surface", vi: "Bề mặt" },
  { key: "text", en: "Text", vi: "Chữ" },
  { key: "accent", en: "Accent", vi: "Màu nhấn" },
];

const SHAPES: { id: Shape; en: string; vi: string; radius: string }[] = [
  { id: "sharp", en: "Sharp", vi: "Vuông", radius: "4px" },
  { id: "soft", en: "Soft", vi: "Mềm", radius: "10px" },
  { id: "round", en: "Round", vi: "Bo tròn", radius: "18px" },
];

const DEMO_TASKS_EN = [
  { id: 1, text: "Ship v0.8.2 release notes", done: true },
  { id: 2, text: "Test inline image sync on Mac + Linux", done: false },
  { id: 3, text: "Share custom look code in Discord", done: false },
];

const DEMO_TASKS_VI = [
  { id: 1, text: "Hoàn thiện ghi chú bản 0.8.2", done: true },
  { id: 2, text: "Kiểm tra đồng bộ ảnh trên Mac & Linux", done: false },
  { id: 3, text: "Chia sẻ mã giao diện lên Discord", done: false },
];

export function LookStudio() {
  const { lookId, setLook, lang } = useSite();
  const baseLook = lookById(lookId);
  const [colors, setColors] = useState<Colors>(baseLook.colors);
  const [activeField, setActiveField] = useState<keyof Colors>("accent");
  const [hexDraft, setHexDraft] = useState<string>(baseLook.colors.accent);
  const [shape, setShape] = useState<Shape>(baseLook.shape);
  const [copied, setCopied] = useState(false);
  const [doneIds, setDoneIds] = useState<number[]>([1]);

  useEffect(() => {
    setColors(baseLook.colors);
    setHexDraft(baseLook.colors.accent);
    setActiveField("accent");
    setShape(baseLook.shape);
    setCopied(false);
  }, [baseLook]);

  const swatchesForField = useMemo(() => {
    const seen = new Set<string>();
    const out: { hex: string; name: string }[] = [];
    for (const l of LOOKS) {
      const hex = l.colors[activeField].toLowerCase();
      if (!seen.has(hex)) {
        seen.add(hex);
        out.push({ hex, name: l.name });
      }
    }
    return out;
  }, [activeField]);

  const tasks = lang === "vi" ? DEMO_TASKS_VI : DEMO_TASKS_EN;
  const doneCount = tasks.filter((t) => doneIds.includes(t.id)).length;

  const { ratio, warnings, isDark } = useMemo(() => {
    const bg = parseHex(colors.bg);
    const text = parseHex(colors.text);
    const accent = parseHex(colors.accent);
    const out: string[] = [];
    let textRatio = 21;
    if (bg && text) {
      textRatio = contrast(text, bg);
      if (textRatio < TEXT_CONTRAST_MIN) {
        out.push(
          lang === "vi"
            ? `Chữ và nền quá giống nhau (${textRatio.toFixed(1)}:1, cần 4.5:1).`
            : `Text and background are too close (${textRatio.toFixed(1)}:1, needs 4.5:1).`,
        );
      }
    }
    if (bg && accent && contrast(accent, bg) < ACCENT_FILL_MIN) {
      out.push(
        lang === "vi"
          ? "Màu nhấn hơi chìm trên nền. Hãy chọn màu nổi bật hơn."
          : "Accent is too faint on the background. Pick a stronger color.",
      );
    }
    const dark = bg ? luminance(bg) < 0.25 : baseLook.base === "dark";
    return { ratio: textRatio, warnings: out, isDark: dark };
  }, [colors, baseLook.base, lang]);

  const accentRgb = parseHex(colors.accent);
  const onAccent =
    [colors.text, colors.bg, "#000000", "#ffffff"].find((c) => {
      const fg = parseHex(c);
      return accentRgb && fg && contrast(accentRgb, fg) >= TEXT_CONTRAST_MIN;
    }) ?? "#000000";

  const customLook: Look = useMemo(
    () => ({
      id: "custom",
      name: `${baseLook.name} Custom`,
      base: isDark ? "dark" : "light",
      colors,
      shape,
      font: baseLook.font,
    }),
    [baseLook.name, baseLook.font, isDark, colors, shape],
  );

  const shareCode = useMemo(() => encodeLookCode(customLook), [customLook]);
  const radius = SHAPES.find((s) => s.id === shape)?.radius ?? "10px";

  const setColor = (key: keyof Colors) => (value: string) => {
    setHexDraft(value);
    const hex = parseHex(value);
    if (hex) {
      setColors((prev) => ({ ...prev, [key]: toHex(hex) }));
      setCopied(false);
    }
  };

  const toggleTask = (id: number) => {
    setDoneIds((prev) => (prev.includes(id) ? prev.filter((x) => x !== id) : [...prev, id]));
  };

  // Visitor's own colors scoped strictly to the miniature app preview.
  const previewVars = {
    "--studio-bg": colors.bg,
    "--studio-surface": colors.surface,
    "--studio-text": colors.text,
    "--studio-accent": colors.accent,
    "--studio-on-accent": onAccent,
    "--studio-radius": radius,
  } as React.CSSProperties;

  return (
    <div className="studio">
      <div className="studio__controls">
        <div className="studio__group">
          <span className="studio__label">
            {lang === "vi" ? "1. Bắt đầu từ giao diện mẫu" : "1. Start from a preset"}
          </span>
          <div className="studio__presets" role="radiogroup" aria-label="Preset looks">
            {LOOKS.map((look) => (
              <button
                key={look.id}
                type="button"
                role="radio"
                aria-checked={look.id === lookId}
                className="studio__preset"
                data-look={look.id}
                onClick={() => setLook(look.id)}
              >
                <span className="studio__preset-dot" aria-hidden="true" />
                <span>{look.name}</span>
              </button>
            ))}
          </div>
        </div>

        <div className="studio__group">
          <div className="studio__label-row">
            <span className="studio__label">
              {lang === "vi" ? "2. Tự phối 4 màu" : "2. Tune 4 colors"}
            </span>
            <span className="studio__contrast" data-ok={warnings.length === 0}>
              {warnings.length === 0 ? `AA ${ratio.toFixed(1)}:1 ✓` : `AA ${ratio.toFixed(1)}:1`}
            </span>
          </div>
          <div className="studio__pickers" role="tablist" aria-label="Color roles">
            {COLOR_FIELDS.map((f) => {
              const selected = activeField === f.key;
              return (
                <button
                  key={f.key}
                  type="button"
                  role="tab"
                  aria-selected={selected}
                  className="studio__picker"
                  onClick={() => {
                    setActiveField(f.key);
                    setHexDraft(colors[f.key]);
                  }}
                >
                  <span
                    className="studio__swatch-dot"
                    style={{ background: colors[f.key] }}
                    aria-hidden="true"
                  />
                  <span className="studio__picker-meta">
                    <strong>{lang === "vi" ? f.vi : f.en}</strong>
                    <code>{colors[f.key]}</code>
                  </span>
                </button>
              );
            })}
          </div>
          <div className="studio__palette-row">
            <div className="studio__chips" role="group" aria-label="Mix color swatches">
              {swatchesForField.map((sw) => (
                <button
                  key={sw.hex}
                  type="button"
                  className="studio__chip"
                  data-active={colors[activeField].toLowerCase() === sw.hex}
                  style={{ background: sw.hex }}
                  title={`${sw.name} (${sw.hex})`}
                  aria-label={`${sw.name} ${sw.hex}`}
                  onClick={() => setColor(activeField)(sw.hex)}
                />
              ))}
            </div>
            <input
              type="text"
              className="studio__hex-input"
              value={hexDraft}
              maxLength={7}
              spellCheck={false}
              aria-label="Hex color value"
              onChange={(e) => setColor(activeField)(e.target.value)}
            />
          </div>
          {warnings.length > 0 && (
            <div className="studio__warnings" aria-live="polite">
              {warnings.map((w) => (
                <p key={w}>{w}</p>
              ))}
            </div>
          )}
        </div>

        <div className="studio__group">
          <span className="studio__label">
            {lang === "vi" ? "3. Độ bo góc" : "3. Corner shape"}
          </span>
          <div className="studio__shapes" role="radiogroup" aria-label="Corner shape">
            {SHAPES.map((s) => (
              <button
                key={s.id}
                type="button"
                role="radio"
                aria-checked={shape === s.id}
                className="studio__shape-btn"
                onClick={() => {
                  setShape(s.id);
                  setCopied(false);
                }}
              >
                {lang === "vi" ? s.vi : s.en}
              </button>
            ))}
          </div>
        </div>

        <div className="studio__group">
          <span className="studio__label">
            {lang === "vi" ? "4. Dán mã này vào Posthaste" : "4. Paste this code into Posthaste"}
          </span>
          <div className="studio__share">
            <input
              type="text"
              className="studio__code"
              value={shareCode}
              readOnly
              aria-label="Custom look share code"
              onFocus={(e) => e.currentTarget.select()}
            />
            <button
              type="button"
              className="btn btn--small"
              onClick={() => {
                if (typeof navigator !== "undefined" && navigator.clipboard) {
                  navigator.clipboard.writeText(shareCode).catch(() => {});
                }
                setCopied(true);
                window.setTimeout(() => setCopied(false), 1800);
              }}
            >
              {copied
                ? lang === "vi"
                  ? "Đã chép ✓"
                  : "Copied ✓"
                : lang === "vi"
                  ? "Chép mã"
                  : "Copy code"}
            </button>
          </div>
        </div>
      </div>

      {/* Live miniature Posthaste desktop app wearing the visitor's custom colors */}
      <div className="studio__stage" style={previewVars} aria-label="Live Posthaste app preview">
        <div className="app-mock__capture">
          <div className="app-mock__capture-head">
            <span className="app-mock__bar" />
            <strong>Posthaste</strong>
            <span className="app-mock__muted">from Chrome</span>
          </div>
          <div className="app-mock__capture-input">
            <span>
              {lang === "vi"
                ? "Gửi mã giao diện mới cho nhóm"
                : "Send the new look code to the team"}
            </span>
            <span className="app-mock__caret" aria-hidden="true" />
            <span className="app-mock__save">{lang === "vi" ? "Enter lưu" : "Enter save"}</span>
          </div>
        </div>

        <div className="app-mock__today">
          <div className="app-mock__today-head">
            <strong>{lang === "vi" ? "Hôm nay" : "Today"}</strong>
            <span className="app-mock__count">
              {doneCount}/{tasks.length}
            </span>
          </div>
          <ul className="app-mock__list">
            {tasks.map((t) => {
              const checked = doneIds.includes(t.id);
              return (
                <li key={t.id}>
                  <button
                    type="button"
                    className="app-mock__row"
                    data-done={checked}
                    onClick={() => toggleTask(t.id)}
                  >
                    <span className="app-mock__check" aria-hidden="true">
                      {checked ? "✓" : ""}
                    </span>
                    <span className="app-mock__text">{t.text}</span>
                  </button>
                </li>
              );
            })}
          </ul>
        </div>

        <div className="app-mock__pill">
          <span className="app-mock__pill-dot" aria-hidden="true" />
          <span className="app-mock__pill-text">
            {lang === "vi" ? "Đang tập trung · 0.8.2" : "Focusing · Ship v0.8.2"}
          </span>
          <span className="app-mock__pill-done">✓</span>
        </div>
      </div>
    </div>
  );
}
