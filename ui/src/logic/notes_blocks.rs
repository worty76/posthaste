//! Inline block parsing, serialization, and pasted-command detection for the
//! floating Project Notes editor.

pub const IMG_PREFIX: &str = "![image](ph-img:";
pub const IMG_SUFFIX: &str = ")";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BlockKind {
    Text(String),
    Image(String),
    Code(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorBlock {
    pub key: u64,
    pub kind: BlockKind,
}

pub fn parse_img_line(line: &str) -> Option<&str> {
    let trimmed = line.trim();
    trimmed
        .strip_prefix(IMG_PREFIX)
        .and_then(|s| s.strip_suffix(IMG_SUFFIX))
        .filter(|id| !id.is_empty())
}

pub fn parse_body_blocks(body: &str, next_key: &mut u64) -> Vec<EditorBlock> {
    let mut alloc = || {
        let k = *next_key;
        *next_key += 1;
        k
    };
    let mut out = Vec::new();
    let mut text_buf: Vec<&str> = Vec::new();
    let lines: Vec<&str> = body.split('\n').collect();
    let mut i = 0;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim();

        if let Some(id) = parse_img_line(line) {
            out.push(EditorBlock {
                key: alloc(),
                kind: BlockKind::Text(text_buf.join("\n")),
            });
            text_buf.clear();
            out.push(EditorBlock {
                key: alloc(),
                kind: BlockKind::Image(id.to_owned()),
            });
            i += 1;
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("```") {
            // Single-line fence: ```cmd```
            if let Some(inline) = rest.strip_suffix("```").filter(|s| !s.trim().is_empty()) {
                out.push(EditorBlock {
                    key: alloc(),
                    kind: BlockKind::Text(text_buf.join("\n")),
                });
                text_buf.clear();
                out.push(EditorBlock {
                    key: alloc(),
                    kind: BlockKind::Code(inline.trim().to_owned()),
                });
                i += 1;
                continue;
            }
            // Multi-line fence: find matching closing ```; if none exists, treat as plain text.
            if let Some(end_rel) = lines[i + 1..].iter().position(|l| l.trim() == "```") {
                out.push(EditorBlock {
                    key: alloc(),
                    kind: BlockKind::Text(text_buf.join("\n")),
                });
                text_buf.clear();
                let code = lines[i + 1..i + 1 + end_rel].join("\n");
                out.push(EditorBlock {
                    key: alloc(),
                    kind: BlockKind::Code(code),
                });
                i += end_rel + 2;
                continue;
            }
        }

        text_buf.push(line);
        i += 1;
    }

    out.push(EditorBlock {
        key: alloc(),
        kind: BlockKind::Text(text_buf.join("\n")),
    });
    out
}

pub fn join_body_blocks(blocks: &[EditorBlock]) -> String {
    let mut parts: Vec<String> = Vec::with_capacity(blocks.len());
    for block in blocks {
        match &block.kind {
            BlockKind::Text(t) => parts.push(t.clone()),
            BlockKind::Image(id) => parts.push(format!("{IMG_PREFIX}{id}{IMG_SUFFIX}")),
            BlockKind::Code(cmd) => parts.push(format!("```sh\n{cmd}\n```")),
        }
    }
    parts.join("\n")
}

pub fn excerpt(body: &str) -> String {
    let line = body
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && parse_img_line(l).is_none() && !l.starts_with("```"))
        .unwrap_or("");
    let mut out: String = line.chars().take(68).collect();
    if line.chars().count() > 68 {
        out.push('…');
    }
    out
}

pub fn utf16_to_byte_idx(s: &str, utf16_pos: usize) -> usize {
    let mut u16_count = 0usize;
    for (byte_idx, ch) in s.char_indices() {
        if u16_count >= utf16_pos {
            return byte_idx;
        }
        u16_count += ch.len_utf16();
    }
    s.len()
}

/// Unambiguous CLI executables that rarely begin ordinary prose sentences.
const STRONG_CLIS: &[&str] = &[
    "git",
    "npm",
    "npx",
    "pnpm",
    "yarn",
    "bun",
    "cargo",
    "rustup",
    "rustc",
    "docker",
    "docker-compose",
    "kubectl",
    "helm",
    "terraform",
    "ssh",
    "scp",
    "rsync",
    "curl",
    "wget",
    "psql",
    "mysql",
    "redis-cli",
    "sqlite3",
    "systemctl",
    "journalctl",
    "sudo",
    "chmod",
    "chown",
    "mkdir",
    "tar",
    "grep",
    "rg",
    "sed",
    "awk",
    "brew",
    "apt",
    "apt-get",
    "pip",
    "pip3",
    "uv",
    "python",
    "python3",
    "node",
    "deno",
    "cmake",
    "gh",
    "aws",
    "gcloud",
    "az",
    "flyctl",
    "vercel",
    "cloudflared",
    "tailscale",
    "ffmpeg",
    "lsof",
    "pkill",
    "nginx",
    "caddy",
    "pm2",
    "tmux",
    "pytest",
    "uvicorn",
];

/// Common shell commands that are also everyday English words: require a CLI
/// signal (flag, path, pipe, chaining, or subcommand) before auto-formatting.
const AMBIGUOUS_CLIS: &[&str] = &[
    "go", "make", "find", "kill", "cat", "tail", "head", "echo", "export", "source", "env", "cd",
    "ls", "rm", "cp", "mv", "ln", "ps", "fly", "screen",
];

const ENGLISH_AUX: &[&str] = &[
    "is", "was", "are", "were", "will", "would", "can", "could", "should", "does", "did", "has",
    "have", "had",
];

/// Returns `Some(cleaned_command)` if pasted text looks like a shell command
/// or fenced code block, or `None` for normal prose.
pub fn detect_pasted_command(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }

    // 1. Explicit markdown code fence (multi-line ```lang\n...\n``` or single-line ```cmd```).
    if let Some(rest) = trimmed.strip_prefix("```") {
        if let Some(inner) = rest.strip_suffix("```") {
            let cleaned = if let Some(after_lang) = inner.find('\n') {
                inner[after_lang + 1..].trim_end_matches('\n').trim_end()
            } else {
                inner.trim()
            };
            if !cleaned.is_empty() {
                return Some(cleaned.to_owned());
            }
        }
    }

    // 1b. Single-backtick wrapped command (`npm run dev`).
    let candidate = if let Some(inner) = trimmed
        .strip_prefix('`')
        .and_then(|s| s.strip_suffix('`'))
        .filter(|s| !s.contains('`') && !s.trim().is_empty())
    {
        inner.trim()
    } else {
        trimmed
    };

    let lines: Vec<&str> = candidate.lines().collect();
    if lines.len() > 25 {
        return None;
    }

    // 2. Explicit shell prompt `$ ...`.
    let non_empty: Vec<&str> = lines
        .iter()
        .copied()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if !non_empty.is_empty() && non_empty.iter().all(|l| l.starts_with("$ ")) {
        let stripped: Vec<&str> = non_empty
            .iter()
            .filter_map(|l| l.strip_prefix("$ "))
            .collect();
        let joined = stripped.join("\n");
        if !joined.trim().is_empty() {
            return Some(joined);
        }
    }

    // 3. Heuristic detection on the first non-empty command line.
    let first = *non_empty.first()?;
    let tokens: Vec<&str> = first.split_whitespace().collect();
    if tokens.is_empty() {
        return None;
    }

    // Skip leading `ENV_VAR=value` prefixes when identifying the executable.
    let mut cmd_idx = 0;
    while cmd_idx < tokens.len() && is_env_assignment(tokens[cmd_idx]) {
        cmd_idx += 1;
    }
    let has_env_prefix = cmd_idx > 0 && cmd_idx < tokens.len();
    let cmd = *tokens.get(cmd_idx)?;
    let cmd_lower = cmd.to_ascii_lowercase();
    let next_tok = tokens.get(cmd_idx + 1).copied();

    // Direct executable path (`./script.sh`, `/usr/local/bin/...`).
    if cmd.starts_with("./")
        || cmd.starts_with("~/")
        || cmd.starts_with("/usr/")
        || cmd.starts_with("/bin/")
    {
        return Some(candidate.to_owned());
    }

    // Unambiguous CLI tool (case-insensitive for auto-capitalized pastes like `Npm run dev`).
    if STRONG_CLIS.contains(&cmd_lower.as_str()) {
        if next_tok.is_some_and(|t| ENGLISH_AUX.contains(&t.to_ascii_lowercase().as_str())) {
            return None;
        }
        return Some(candidate.to_owned());
    }

    // `FOO=bar <cmd>` with at least one command token after the assignment.
    if has_env_prefix {
        return Some(candidate.to_owned());
    }

    let has_cli_signal = first.contains(" --")
        || first.contains(" -")
        || first.contains(" && ")
        || first.contains(" || ")
        || first.contains(" | ")
        || first.contains('/')
        || first.contains('=')
        || first.contains('~');

    // Ambiguous shell command + concrete CLI signal.
    if AMBIGUOUS_CLIS.contains(&cmd_lower.as_str()) && has_cli_signal {
        return Some(candidate.to_owned());
    }

    // Shell chaining (`&&`, `||`, `|`) combined with flags/paths.
    if (candidate.contains(" && ") || candidate.contains(" || ") || candidate.contains(" | "))
        && (candidate.contains(" -") || candidate.contains('/'))
    {
        return Some(candidate.to_owned());
    }

    None
}

fn is_env_assignment(token: &str) -> bool {
    let Some((name, _val)) = token.split_once('=') else {
        return false;
    };
    !name.is_empty()
        && name
            .bytes()
            .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit() || b == b'_')
        && name.bytes().next().is_some_and(|b| b.is_ascii_uppercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_common_dev_commands_and_ignores_prose() {
        assert_eq!(
            detect_pasted_command("rsync -az --delete out/ datle@datle-minipc:sites/posthaste/")
                .as_deref(),
            Some("rsync -az --delete out/ datle@datle-minipc:sites/posthaste/")
        );
        assert_eq!(
            detect_pasted_command("git push -u origin release/v0.8.2").as_deref(),
            Some("git push -u origin release/v0.8.2")
        );
        assert_eq!(
            detect_pasted_command("$ cargo test --workspace").as_deref(),
            Some("cargo test --workspace")
        );
        assert_eq!(
            detect_pasted_command("NEXT_PUBLIC_DL_COUNTER=/dl npm run build").as_deref(),
            Some("NEXT_PUBLIC_DL_COUNTER=/dl npm run build")
        );
        assert_eq!(
            detect_pasted_command("```bash\ndocker compose up -d\n```").as_deref(),
            Some("docker compose up -d")
        );
        assert_eq!(
            detect_pasted_command("```Npm run dev```").as_deref(),
            Some("Npm run dev")
        );
        assert_eq!(
            detect_pasted_command("`npm run dev`").as_deref(),
            Some("npm run dev")
        );
        assert_eq!(
            detect_pasted_command("Npm run dev").as_deref(),
            Some("Npm run dev")
        );
        assert_eq!(
            detect_pasted_command("./scripts/e2e-linux.sh").as_deref(),
            Some("./scripts/e2e-linux.sh")
        );
        assert_eq!(
            detect_pasted_command("rm -rf dist/").as_deref(),
            Some("rm -rf dist/")
        );

        // Normal prose should NOT be converted into a command block.
        assert_eq!(
            detect_pasted_command("git is a version control system."),
            None
        );
        assert_eq!(
            detect_pasted_command("make sure we test this before release"),
            None
        );
        assert_eq!(detect_pasted_command("go to the meeting at 3pm"), None);
        assert_eq!(
            detect_pasted_command("find a better color for the button"),
            None
        );
        assert_eq!(detect_pasted_command("Hello world"), None);
    }

    #[test]
    fn body_blocks_round_trip_text_code_and_images() {
        let raw = "Deploy steps\n```sh\nrsync -az out/ server:/app\n```\nAfter deploy\n![image](ph-img:img-1)\nDone";
        let mut next = 1;
        let blocks = parse_body_blocks(raw, &mut next);
        assert_eq!(blocks.len(), 5);
        assert_eq!(blocks[0].kind, BlockKind::Text("Deploy steps".into()));
        assert_eq!(
            blocks[1].kind,
            BlockKind::Code("rsync -az out/ server:/app".into())
        );
        assert_eq!(blocks[2].kind, BlockKind::Text("After deploy".into()));
        assert_eq!(blocks[3].kind, BlockKind::Image("img-1".into()));
        assert_eq!(blocks[4].kind, BlockKind::Text("Done".into()));
        assert_eq!(join_body_blocks(&blocks), raw);
        assert_eq!(excerpt(raw), "Deploy steps");
    }
}
