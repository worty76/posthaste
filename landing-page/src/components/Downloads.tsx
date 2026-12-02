"use client";

// One big button for the visitor's system, the others as rows. Without
// JavaScript (or before hydration) all three are rows, none guessed.

import { useEffect, useState } from "react";
import { useOs, OS_LABEL, type Os } from "./os";
import { useSite } from "./SiteState";
import type { Download } from "@/config";
import { trackedUrl } from "@/lib/tracking";

const ORDER: Os[] = ["mac", "windows", "linux"];
const MAC_FIX_CMD = "xattr -cr /Applications/Posthaste.app";
// Set at build time (`NEXT_PUBLIC_DL_COUNTER=/dl npm run build`): installer
// links then go through our own download counter. Off in development.
const COUNTER = process.env.NEXT_PUBLIC_DL_COUNTER;

export function Downloads({
  downloads,
  linuxExtras,
  releasesUrl,
}: {
  downloads: Record<Os, Download | null>;
  linuxExtras: Download[];
  releasesUrl: string;
}) {
  const os = useOs();
  const { lang } = useSite();
  const vi = lang === "vi";
  const [copied, setCopied] = useState(false);
  // A campaign tag from the page's own address (?ref=…), read once and kept
  // in memory only: nothing is stored in the browser.
  const [ref, setRef] = useState<string | null>(null);
  useEffect(() => {
    setRef(new URLSearchParams(window.location.search).get("ref"));
  }, []);
  const link = (url: string) => trackedUrl(url, COUNTER, ref);
  const main = os ? downloads[os] : null;
  const rest = ORDER.filter((p) => !(main && p === os));

  const copyMacCmd = async () => {
    try {
      await navigator.clipboard.writeText(MAC_FIX_CMD);
      setCopied(true);
      setTimeout(() => setCopied(false), 2000);
    } catch {
      // Clipboard unavailable; command stays selectable.
    }
  };

  return (
    <div className="downloads">
      {main && os && (
        <a className="btn btn--big" href={link(main.url)}>
          {vi ? `Tải cho ${OS_LABEL[os]}` : `Download for ${OS_LABEL[os]}`}
          <span className="btn__sub">{main.label}</span>
        </a>
      )}
      {main && os === "mac" && (
        <aside className="downloads__notice" aria-label="macOS first-open note">
          <div className="downloads__notice-head">
            <span className="downloads__notice-tag">
              {vi ? "Lần mở đầu trên macOS" : "First open on macOS"}
            </span>
          </div>
          <p className="downloads__notice-body">
            {vi ? (
              <>
                Bản phát hành độc lập chưa ký Apple. Nếu macOS báo không thể mở hoặc tệp bị hỏng,
                hãy kéo vào <strong>Applications</strong> rồi chạy một lần trong Terminal:
              </>
            ) : (
              <>
                Unsigned indie build. If macOS says the app cannot be verified or is damaged, move
                it to <strong>Applications</strong> and run once in Terminal:
              </>
            )}
          </p>
          <div className="downloads__cmd">
            <code>{MAC_FIX_CMD}</code>
            <button type="button" className="downloads__copy" onClick={copyMacCmd}>
              {copied ? (vi ? "Đã chép" : "Copied") : vi ? "Sao chép" : "Copy"}
            </button>
          </div>
        </aside>
      )}
      {main && os === "windows" && (
        <aside className="downloads__notice" aria-label="Windows first-open note">
          <div className="downloads__notice-head">
            <span className="downloads__notice-tag">
              {vi ? "Lần mở đầu trên Windows" : "First open on Windows"}
            </span>
          </div>
          <p className="downloads__notice-body">
            {vi ? (
              <>
                Nếu SmartScreen cảnh báo bản mới, chọn <strong>More info</strong> →{" "}
                <strong>Run anyway</strong>.
              </>
            ) : (
              <>
                If SmartScreen warns on a new release, click <strong>More info</strong> →{" "}
                <strong>Run anyway</strong>.
              </>
            )}
          </p>
        </aside>
      )}
      {main && os === "linux" && (
        <aside className="downloads__notice" aria-label="Linux first-open note">
          <div className="downloads__notice-head">
            <span className="downloads__notice-tag">
              {vi ? "Lần mở đầu trên Linux" : "First open on Linux"}
            </span>
          </div>
          <p className="downloads__notice-body">
            {vi ? (
              <>
                Với <code>.AppImage</code>, chạy <code>chmod +x Posthaste_*.AppImage</code> trước,
                hoặc cài trực tiếp gói <code>.deb</code> / <code>.rpm</code>.
              </>
            ) : (
              <>
                For <code>.AppImage</code>, run <code>chmod +x Posthaste_*.AppImage</code> first, or
                install the <code>.deb</code> / <code>.rpm</code> package directly.
              </>
            )}
          </p>
        </aside>
      )}
      {main && os === "linux" && linuxExtras.length > 0 && (
        <p className="downloads__also">
          {vi ? "Hoặc dùng " : "Also as "}
          {linuxExtras.map((x, i) => (
            <span key={x.url}>
              {i > 0 && (vi ? " hoặc " : " or ")}
              <a href={link(x.url)}>{x.label}</a>
            </span>
          ))}
          .
        </p>
      )}
      <ul className="downloads__rows">
        {rest.map((p) => {
          const d = downloads[p];
          return (
            <li className="downloads__row" key={p}>
              <span className="downloads__os">{OS_LABEL[p]}</span>
              {d ? (
                <a href={link(d.url)}>{d.label}</a>
              ) : (
                <a href={releasesUrl}>{vi ? "Chưa có trong bản này" : "Not in this release yet"}</a>
              )}
              {p === "linux" &&
                linuxExtras.map((x) => (
                  <a key={x.url} href={link(x.url)}>
                    {x.label}
                  </a>
                ))}
            </li>
          );
        })}
      </ul>
      {COUNTER && (
        <p className="downloads__hint">
          {vi
            ? "Lượt tải được đếm ở dạng tổng hợp (nền tảng, phiên bản và quốc gia). Không lưu thông tin cá nhân."
            : "Downloads are counted in aggregate (platform, version and country). Nothing about you is stored."}
        </p>
      )}
      <p className="downloads__hint">
        Free Windows code signing provided by{" "}
        <a href="https://signpath.io" rel="noreferrer">
          SignPath.io
        </a>
        , certificate by{" "}
        <a href="https://signpath.org" rel="noreferrer">
          SignPath Foundation
        </a>
        .
      </p>
    </div>
  );
}
