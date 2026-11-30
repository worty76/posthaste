// Everything that can change lives here. Nothing else on the site hard-codes
// product facts, and no download URL is ever invented.

/** One installer per platform, as named in the GitHub release. */
export interface Download {
  url: string;
  /** e.g. "Apple Silicon", ".AppImage". */
  label: string;
}

export type Platform = "mac" | "windows" | "linux";

const RELEASE = "https://github.com/worty76/posthaste/releases/download/v0.8.2";

export const PRODUCT = {
  name: "Posthaste",
  /** From src-tauri/Cargo.toml [workspace.package] version. */
  version: "0.8.2",
  repoUrl: "https://github.com/worty76/Posthaste",
  releasesUrl: "https://github.com/worty76/Posthaste/releases/latest",
  /** The community server. A plain link in the header; the page loads nothing from Discord. */
  discordUrl: "https://discord.gg/t3Pm7c7JE2",
  /** Support / donation page linked from the header. */
  supportUrl: "https://worty.id.vn/support",
  /** The canonical home; canonical and share URLs use it. */
  siteUrl: "https://posthaste.ink" as string | null,
  /**
   * The v0.8.2 installers, named the way the release workflow names them.
   * The build replaces these with the latest release's assets
   * when it can reach the GitHub API (see getDownloads in app/page.tsx);
   * null would mean "not released for this platform".
   */
  downloads: {
    mac: { url: `${RELEASE}/Posthaste_0.8.2_aarch64.dmg`, label: "Apple Silicon, .dmg" },
    windows: { url: `${RELEASE}/Posthaste_0.8.2_x64-setup.exe`, label: "64-bit installer, .exe" },
    linux: { url: `${RELEASE}/Posthaste_0.8.2_amd64.AppImage`, label: "x86-64, .AppImage" },
  } as Record<Platform, Download | null>,
  /** Extra Linux packages from the same release. */
  linuxExtras: [
    { url: `${RELEASE}/Posthaste_0.8.2_amd64.deb`, label: ".deb" },
    { url: `${RELEASE}/Posthaste-0.8.2-1.x86_64.rpm`, label: ".rpm" },
  ] as Download[],
} as const;

/** The demo film in `public/demo/`. Same-origin files; `seconds` is the film's own length. */
export const DEMO_VIDEO = {
  src: "/demo/posthaste-film-v2.mp4?v=1",
  poster: "/demo/posthaste-film-v2-poster.jpg?v=1",
  seconds: 52,
} as const;

/** The sync film in `public/demo/`. Same-origin files; `seconds` is the film's own length. */
export const SYNC_VIDEO = {
  src: "/demo/posthaste-sync.mp4?v=1",
  poster: "/demo/posthaste-sync-poster.jpg?v=1",
  seconds: 26,
} as const;

/** Release notes written for people, by version. They replace the automatic
    release body (commit subjects) in the changelog. */
export const RELEASE_NOTES: Record<string, string[]> = {
  "0.8.2": [
    "Paste images directly into Project Notes with ⌘V / Ctrl+V: screenshots and copied images appear inline right at your cursor between paragraphs, stored locally in Posthaste with no file picker needed.",
    "In-app image viewer (lightbox) in both Project Notes and Note details: click any image to inspect it full-size inside Posthaste — zoom with click or +/-/0, drag to pan around zoomed images, step with ←/→, and close with Esc without ever opening an external app.",
    "Peer-to-peer sync now covers Project Notes and their inline pasted images (streamed in encrypted chunks on demand between paired devices, with zero extra setup).",
    "Auto-formatted command blocks in Project Notes: paste a shell command (git, docker, rsync, ssh, npm, cargo, and more) to turn it into an editable monospace block with a one-click Copy button.",
  ],
  "0.8.1": [
    "Optional categories for Project Notes: label any note (Idea, Spec, Meeting, Ops, or your own) with autocomplete from existing categories and jump straight to the category field with ⌘T / Ctrl+T.",
    "Filter notes inside a project with one-click category pills, spot each note's category badge at a glance, and inherit the active filter automatically when creating a new note.",
    "Compact project picker: the floating Project Notes window now opens at a smaller size when picking a project and expands smoothly to full size once you open a project's notes or editor.",
  ],
  "0.8.0": [
    "Floating Project Notes window (⌘⌃O on macOS · Ctrl+Alt+O on Windows & Linux, customizable in Settings → Keyboard), kept completely separate from daily to-dos.",
    "Fast 3-step keyboard flow: search and pick a project (with project color dots), browse or create notes inside that project (⌘N), and write in a distraction-free auto-saving editor.",
    "Remembers the last note you closed so pressing the Notes shortcut again jumps straight back to where you left off.",
  ],
  "0.7.6": [
    "Nearby device discovery for sync: find your other Posthaste computers on the same Wi-Fi automatically and pair by confirming a matching 6-digit code (with pairing codes still available across networks).",
    "Quiet Feedback button in the corner of Settings to report bugs, suggest improvements, or propose new features via GitHub or Markdown copy (with zero telemetry).",
  ],
  "0.7.5": [
    "Command Palette (⌘K / Ctrl+K) in the inbox to jump to views, projects, looks, or actions in a few keystrokes.",
    "Translucent glass mode on macOS across every window, synced automatically to your active look's light or dark base.",
    "Look Editor Palette Assistant: live mini-preview with WCAG AA contrast badge, curated light/dark presets, an interactive Around color 6-harmony generator, and one-click Fix contrast.",
    "Calmer Today window with hairline group headers and a collapsible Completed drawer.",
    "Quick Capture tints its header mark with the selected project's color and adds one-step Undo after AI polish.",
    "Focus pill shows a step-progress hairline and opens Note details on double-click or from its hover action.",
  ],
  "0.7.4": [
    "Posthaste now speaks Spanish (Español), German (Deutsch), Korean (한국어) and Hindi (हिन्दी), alongside English and Vietnamese.",
    "Tabbed Settings: switch between General, Keyboard, Appearance, AI, Devices and Data with clicks or ←/→ arrow keys.",
    "Cleaner Note details layout: description sits directly below the title, with a compact scrollable steps list and a lightweight Add files action.",
    "Cleaner note rows in the inbox: Focus and Open details stay one click away, while Edit, Copy, Later, Archive and Delete sit in a compact More actions menu with shortcut caps.",
    "Quick Capture on Linux now focuses the note field whenever the window gains focus, and Ctrl+V / Shift+Insert paste reliably on Wayland (including from virtual keyboards and dictation tools).",
  ],
  "0.7.3": [
    "Floating Focus pill: press F on any open note in Today or the inbox to keep it quietly in view.",
    "Draggable pill with smooth scrolling for long titles, step progress, and one-click completion.",
    "Today and the inbox highlight the active note with a Focusing badge.",
  ],
  "0.7.2": [
    "Faster project lists and counts with large note collections.",
    "Sharper text: whole-pixel type sizes and clearer hint text in every look.",
    "Windows that are hidden no longer refresh in the background.",
  ],
  "0.7.1": [
    "Text size setting (Small, Standard, Large) across all windows.",
    "Carried-over date tags in Today now sit below the title so long notes aren't cut off.",
    "Note details titles wrap up to three lines beneath a compact top bar.",
  ],
  "0.7.0": [
    "Projects: group notes with custom colors, filter with #, and assign with P.",
    "Quick Capture project slots (⌘1–9 / Ctrl+1–9) and project picker (⌘P / Ctrl+P).",
    "Steps in Note details: ordered one-line items ticked with Space.",
    "Instant, flash-free floating panels on macOS.",
  ],
  "0.6.4": [
    "Collapsible sidebar icon rail (⌘B / Ctrl+B).",
    "Smoother Settings updates and Look editor alignment.",
    "Clean first-frame floating window open on macOS.",
  ],
  "0.6.3": [
    "Cleaner shortcut recording in Settings with click-to-cancel.",
    "Single-frame quick capture open without flashing.",
  ],
  "0.6.2": [
    "Floating capture, Today and note details windows now paint edge to edge on Linux.",
    "The New note button in the inbox no longer clips its shortcut cap.",
  ],
  "0.6.1": [
    "If you ever open an older copy of Posthaste on a newer database, the screen now offers a one-click Update button instead of leaving you stuck.",
    "Development builds now use a separate database file so testing never touches your installed app's notes.",
  ],
  "0.6.0": [
    "Experimental device sync: pair two of your own computers with a one-time code under Settings → Devices and keep notes in sync with no account and no central server.",
    "Notes travel directly over encrypted peer-to-peer QUIC (iroh) on the same network, or through a relay that cannot read them when your computers are on different networks.",
    "Edits merge per field, and if you edit the same note on two computers while offline, both versions survive — the losing text is saved as a new inbox note.",
  ],
  "0.5.0": [
    "Three fonts ship inside the app — Be Vietnam Pro, Nunito and Quicksand — so Blueberry, Sakura night and Strawberry Milk read the same on every computer, with Vietnamese covered.",
    "A look can name any font installed on your computer, the way code editors do: type its name in the editor, and if a friend lacks it they still get a readable fallback.",
    "There is no more Plain: Posthaste always wears a look, and light or dark follows the look you picked. The old Light/Dark/System setting is gone.",
    "File dialogs now open attached to the window that asked for them, instead of hiding behind it.",
  ],
  "0.4.0": [
    "Make Posthaste yours: pick a look from the gallery, or make your own with the live editor — every colour, corner and font, previewed as you type.",
    "A look can carry a backdrop image behind your notes, dimmed so the text stays readable.",
    "Share looks two ways: a short code for colour-only looks, or a look file that carries its images with it. Importing checks everything before anything is applied.",
    "Simple looks: keep a look's colours and hide its decorations, one switch in Settings.",
    "Windows take the keyboard the moment they open, even when another app is in front.",
  ],
  "0.3.3": [
    "Posthaste now speaks Vietnamese as well as English. Pick the language in Settings and every window, the tray menu and the file dialogs follow.",
    "The whole interface is rebuilt in Rust, in place of TypeScript.",
    "On a Mac, the note window opens as a panel that does not pull the app you are working in behind it.",
  ],
  "0.3.2": [
    "Choose where the capture and Today windows open, from nine spots on the screen, each set separately.",
    "Export your notes as a Markdown checklist that opens in any editor, and import it back. JSON is still there if you want it.",
    "AI polish works with Claude, OpenAI, Gemini, OpenRouter, Ollama or any OpenAI-compatible server. Keys are kept in your system keychain.",
    "On a Mac, the capture and Today windows no longer pull the app you are working in behind them.",
    "The note window opens on the desktop and display you are using.",
    "Today follows the selected note when you move with the keyboard, and rows show a clear hover in the light theme.",
  ],
  "0.3.1": [
    "Later: set a note aside without archiving it, and bring it back when you are ready.",
    "A calendar to pick a day, with a dot on every day that has notes. Browse earlier days in the Today window.",
    "Notes carried over from an earlier day say where they came from.",
    "Trash: deleted notes wait for 30 days, so you can restore them or delete them for good.",
  ],
  "0.3.0": [
    "Note details: give any note a description and attach files, images and documents.",
    "Search now finds words inside descriptions.",
    "New installers for macOS, Windows and Linux.",
  ],
  "0.2.2": [
    "The Today window: today's notes and the unfinished ones from before, on its own shortcut.",
    "Change the Today shortcut in Settings.",
  ],
  "0.2.1": ["Clicking the page you are already on no longer shows a blank window."],
  "0.2.0": ["Installers for macOS, Windows and Linux."],
};

/** The changelog when GitHub can't be reached at build time. Dates (UTC) and
    links checked against the published releases on 15 Nov 2026. */
export const FALLBACK_RELEASES: { version: string; date: string; url: string; notes: string[] }[] =
  (
    [
      ["0.8.2", "2026-11-30"],
      ["0.8.1", "2026-11-30"],
      ["0.8.0", "2026-11-30"],
      ["0.7.6", "2026-11-29"],
      ["0.7.5", "2026-11-26"],
      ["0.7.4", "2026-11-26"],
      ["0.7.3", "2026-11-24"],
      ["0.7.2", "2026-11-23"],
      ["0.7.1", "2026-11-23"],
      ["0.7.0", "2026-11-22"],
      ["0.6.4", "2026-11-20"],
      ["0.6.3", "2026-11-20"],
      ["0.6.2", "2026-11-20"],
      ["0.6.1", "2026-11-19"],
      ["0.6.0", "2026-11-19"],
      ["0.5.0", "2026-11-19"],
      ["0.4.0", "2026-11-18"],
      ["0.3.3", "2026-11-17"],
      ["0.3.2", "2026-11-16"],
      ["0.3.1", "2026-11-15"],
      ["0.3.0", "2026-11-15"],
      ["0.2.2", "2026-11-14"],
      ["0.2.1", "2026-11-14"],
      ["0.2.0", "2026-11-14"],
    ] as const
  ).map(([version, date]) => ({
    version,
    date,
    url: `https://github.com/worty76/Posthaste/releases/tag/v${version}`,
    notes: RELEASE_NOTES[version] ?? [],
  }));
