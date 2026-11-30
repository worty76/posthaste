//! Dedicated floating Project Notes window (`Cmd+Ctrl+O` / `Ctrl+Alt+O`).
//!
//! Three calm, focused stages in one compact floating panel:
//! 1. **Projects** — search and pick a project (or "All notes").
//! 2. **Notes** — browse/search notes in that project, or create a new one (`⌘N`).
//! 3. **Editor** — distraction-free title + auto-saving body for one note.
//!
//! Reopening the shortcut jumps straight back to the exact note you closed last
//! time; if none is remembered, it opens on the Project picker.

use std::collections::HashMap;

use gloo_timers::callback::Timeout;
use leptos::html;
use leptos::prelude::*;
use leptos::task::spawn_local;
use posthaste_i18n::key;
use posthaste_model::{Os, Page, PageImage, Project};
use wasm_bindgen::JsCast;
use wasm_bindgen_futures::JsFuture;

use crate::browser::{bind_text, copy_text};
use crate::components::{caps, Button, ImageLightbox, Kbd, LightboxItem, ProjectDot, Variant};
use crate::ipc::{api, events};
use crate::logic::attachments::data_url;
use crate::logic::notes_blocks::{
    detect_pasted_command, excerpt, join_body_blocks, parse_body_blocks, utf16_to_byte_idx,
    BlockKind, EditorBlock,
};
use crate::logic::shortcut::has_mod;
use crate::state::{use_appearance, use_i18n, use_settings};

const SAVE_DELAY_MS: u32 = 400;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Stage {
    /// Step 1: search and pick a project (or All notes).
    Projects,
    /// Step 2: browse/search notes inside the chosen project (`None` = All).
    Notes(Option<String>),
    /// Step 3: edit one note (remembers which project list it came from).
    Editor {
        id: String,
        from_project: Option<String>,
    },
}

#[component]
pub fn NotesWindow(os: Os) -> impl IntoView {
    let settings = use_settings();
    let _appearance = use_appearance(settings);
    let i18n = use_i18n(settings);

    let stage = RwSignal::new(Stage::Projects);
    let pages = RwSignal::new(Vec::<Page>::new());
    let projects = RwSignal::new(Vec::<Project>::new());
    let page_images = RwSignal::new(Vec::<PageImage>::new());
    let image_urls = RwSignal::new(HashMap::<String, String>::new());
    let lightbox_index = RwSignal::new(Option::<usize>::None);
    let next_block_key = StoredValue::new(1u64);
    let blocks = RwSignal::new(vec![EditorBlock {
        key: 0,
        kind: BlockKind::Text(String::new()),
    }]);
    // Tracks the focused text block key and UTF-16 caret range for inline paste.
    let active_caret = StoredValue::new(Option::<(u64, usize, usize)>::None);
    // Block key whose Copy button just succeeded (flashes "Copied" briefly).
    let copied_block = RwSignal::new(Option::<u64>::None);
    let copy_timer: StoredValue<Option<Timeout>, LocalStorage> = StoredValue::new_local(None);

    let project_query = RwSignal::new(String::new());
    let project_cursor = RwSignal::new(0usize);

    let note_query = RwSignal::new(String::new());
    let note_cursor = RwSignal::new(0usize);
    let selected_category = RwSignal::new(None::<String>);

    let draft_title = RwSignal::new(String::new());
    let draft_body = RwSignal::new(String::new());
    let draft_project = RwSignal::new(None::<String>);
    let draft_category = RwSignal::new(String::new());
    let dirty = RwSignal::new(false);
    let saving = RwSignal::new(false);
    let error = RwSignal::new(None::<String>);

    let project_search_ref = NodeRef::<html::Input>::new();
    let note_search_ref = NodeRef::<html::Input>::new();
    let title_ref = NodeRef::<html::Input>::new();
    let category_ref = NodeRef::<html::Input>::new();
    let body_ref = NodeRef::<html::Textarea>::new();

    let save_timer: StoredValue<Option<Timeout>, LocalStorage> = StoredValue::new_local(None);

    let project_colors = Memo::new(move |_| {
        projects.with(|list| {
            let mut map = HashMap::new();
            for p in list {
                if let Some(c) = &p.color {
                    map.insert(p.name.clone(), c.clone());
                }
            }
            map
        })
    });

    let active_editor_id = Signal::derive(move || match stage.get() {
        Stage::Editor { id, .. } => Some(id),
        _ => None,
    });

    let load_editor = move |page: &Page, from_project: Option<String>| {
        draft_title.set(page.title.clone());
        draft_body.set(page.body.clone());
        let mut k = next_block_key.get_value();
        let parsed = parse_body_blocks(&page.body, &mut k);
        next_block_key.set_value(k);
        blocks.set(parsed);
        active_caret.set_value(None);
        draft_project.set(page.project.clone());
        draft_category.set(page.category.clone().unwrap_or_default());
        dirty.set(false);
        error.set(None);
        stage.set(Stage::Editor {
            id: page.id.clone(),
            from_project,
        });
    };

    let flush_save = move || {
        save_timer.set_value(None);
        if !dirty.get_untracked() {
            return;
        }
        let Stage::Editor { id, .. } = stage.get_untracked() else {
            return;
        };
        let title = draft_title.get_untracked();
        let body = draft_body.get_untracked();
        let project = draft_project.get_untracked();
        let category = {
            let c = draft_category.get_untracked();
            let trimmed = c.trim().to_owned();
            (!trimmed.is_empty()).then_some(trimmed)
        };
        dirty.set(false);
        saving.set(true);
        spawn_local(async move {
            match api::page_update(&id, &title, &body, project.as_deref(), category.as_deref())
                .await
            {
                Ok(updated) => {
                    pages.update(|list| {
                        if let Some(slot) = list.iter_mut().find(|p| p.id == updated.id) {
                            *slot = updated.clone();
                        }
                    });
                    error.set(None);
                }
                Err(e) => {
                    dirty.set(true);
                    error.set(Some(e.message));
                }
            }
            saving.set(false);
        });
    };

    let schedule_save = move || {
        dirty.set(true);
        let timer = Timeout::new(SAVE_DELAY_MS, move || {
            flush_save();
        });
        save_timer.set_value(Some(timer));
    };

    let open_projects_stage = move || {
        flush_save();
        project_query.set(String::new());
        project_cursor.set(0);
        stage.set(Stage::Projects);
    };

    let open_notes_stage = move |project: Option<String>| {
        flush_save();
        note_query.set(String::new());
        note_cursor.set(0);
        selected_category.set(None);
        stage.set(Stage::Notes(project));
    };

    let open_note = move |page: Page, from_project: Option<String>| {
        flush_save();
        let id = page.id.clone();
        load_editor(&page, from_project);
        spawn_local(async move {
            let _ = api::page_set_last(Some(&id)).await;
        });
    };

    let create_new_in = move |project: Option<String>, category: Option<String>| {
        flush_save();
        let from_project = project.clone();
        spawn_local(async move {
            match api::page_create("", "", project.as_deref(), category.as_deref()).await {
                Ok(page) => {
                    pages.update(|list| list.insert(0, page.clone()));
                    load_editor(&page, from_project);
                    if let Some(el) = title_ref.get() {
                        let _ = el.focus();
                    }
                }
                Err(e) => error.set(Some(e.message)),
            }
        });
    };

    // Focus the right input automatically when switching stages.
    Effect::new(move |_| match stage.get() {
        Stage::Projects => {
            if let Some(el) = project_search_ref.get() {
                let _ = el.focus();
            }
        }
        Stage::Notes(_) => {
            if let Some(el) = note_search_ref.get() {
                let _ = el.focus();
            }
        }
        Stage::Editor { .. } => {
            if draft_title.get_untracked().is_empty() {
                if let Some(el) = title_ref.get() {
                    let _ = el.focus();
                }
            } else if let Some(el) = body_ref.get() {
                let _ = el.focus();
            }
        }
    });

    let refresh = move |restore_last: bool| {
        spawn_local(async move {
            if let Ok(proj_list) = api::projects_list(false).await {
                projects.set(proj_list);
            }
            if let Ok(snap) = api::pages_snapshot(None, None).await {
                let list = snap.pages;
                let last_page = snap
                    .last_page_id
                    .as_deref()
                    .and_then(|id| list.iter().find(|p| p.id == id))
                    .cloned();
                pages.set(list);
                if restore_last {
                    if let Some(page) = last_page {
                        let from = page.project.clone();
                        load_editor(&page, from);
                    } else {
                        project_query.set(String::new());
                        project_cursor.set(0);
                        stage.set(Stage::Projects);
                    }
                }
            }
        });
    };

    refresh(true);

    events::on::<events::NotesShown>(move |()| {
        refresh(true);
    });

    events::on::<events::PagesChanged>(move |()| {
        if !dirty.get_untracked() {
            refresh(false);
        }
    });

    events::on::<events::NotesChanged>(move |()| {
        spawn_local(async move {
            if let Ok(proj_list) = api::projects_list(false).await {
                projects.set(proj_list);
            }
        });
    });

    let close_window = move || {
        save_timer.set_value(None);
        let current_stage = stage.get_untracked();
        let is_dirty = dirty.get_untracked();
        let title = draft_title.get_untracked();
        let body = draft_body.get_untracked();
        let project = draft_project.get_untracked();
        let category = {
            let c = draft_category.get_untracked();
            let trimmed = c.trim().to_owned();
            (!trimmed.is_empty()).then_some(trimmed)
        };
        spawn_local(async move {
            if let Stage::Editor { id, .. } = current_stage {
                if is_dirty {
                    if let Err(e) = api::page_update(
                        &id,
                        &title,
                        &body,
                        project.as_deref(),
                        category.as_deref(),
                    )
                    .await
                    {
                        error.set(Some(e.message));
                        return;
                    }
                    dirty.set(false);
                }
                let _ = api::page_set_last(Some(&id)).await;
            }
            let _ = api::notes_dismiss().await;
        });
    };

    events::on::<events::NotesCloseRequested>(move |()| {
        close_window();
    });

    let toggle_pin = move || {
        let Some(id) = active_editor_id.get_untracked() else {
            return;
        };
        let currently_pinned = pages.with_untracked(|list| {
            list.iter()
                .find(|p| p.id == id)
                .is_some_and(|p| p.pinned_at.is_some())
        });
        spawn_local(async move {
            match api::page_set_pinned(&id, !currently_pinned).await {
                Ok(updated) => {
                    pages.update(|list| {
                        if let Some(slot) = list.iter_mut().find(|p| p.id == updated.id) {
                            *slot = updated;
                        }
                        list.sort_by(|a, b| {
                            b.pinned_at
                                .is_some()
                                .cmp(&a.pinned_at.is_some())
                                .then(b.pinned_at.cmp(&a.pinned_at))
                                .then(b.updated_at.cmp(&a.updated_at))
                        });
                    });
                }
                Err(e) => error.set(Some(e.message)),
            }
        });
    };

    let delete_current = move || {
        let Stage::Editor { id, from_project } = stage.get_untracked() else {
            return;
        };
        save_timer.set_value(None);
        dirty.set(false);
        spawn_local(async move {
            match api::page_delete(&id).await {
                Ok(()) => {
                    pages.update(|list| list.retain(|p| p.id != id));
                    note_query.set(String::new());
                    note_cursor.set(0);
                    stage.set(Stage::Notes(from_project));
                }
                Err(e) => error.set(Some(e.message)),
            }
        });
    };

    // Shrink the floating window on the project picker step and expand it back
    // to full size for the notes list and editor.
    Effect::new(move |_| {
        let compact = matches!(stage.get(), Stage::Projects);
        spawn_local(async move {
            let _ = api::notes_set_compact(compact).await;
        });
    });

    // Load pasted images for the active editor note and close any open lightbox
    // when leaving the editor.
    Effect::new(move |_| match stage.get() {
        Stage::Editor { id, .. } => {
            lightbox_index.set(None);
            page_images.set(Vec::new());
            spawn_local(async move {
                if let Ok(list) = api::page_images_list(&id).await {
                    let still_same = matches!(
                        stage.get_untracked(),
                        Stage::Editor { id: ref cur, .. } if cur == &id
                    );
                    if !still_same {
                        return;
                    }
                    page_images.set(list.clone());
                    // Ensure any image saved on this page without an inline marker still appears.
                    for img in &list {
                        let has_marker = blocks.with_untracked(|bs| {
                            bs.iter()
                                .any(|b| matches!(&b.kind, BlockKind::Image(id) if id == &img.id))
                        });
                        if !has_marker {
                            let img_key = next_block_key.get_value();
                            let txt_key = img_key + 1;
                            next_block_key.set_value(txt_key + 1);
                            blocks.update(|bs| {
                                bs.push(EditorBlock {
                                    key: img_key,
                                    kind: BlockKind::Image(img.id.clone()),
                                });
                                bs.push(EditorBlock {
                                    key: txt_key,
                                    kind: BlockKind::Text(String::new()),
                                });
                            });
                        }
                    }
                    for img in list {
                        let known = image_urls.with_untracked(|m| m.contains_key(&img.id));
                        if known {
                            continue;
                        }
                        let (img_id, mime) = (img.id, img.mime);
                        spawn_local(async move {
                            if let Ok(bytes) = api::page_image_bytes(&img_id).await {
                                let url = data_url(&bytes, &mime);
                                image_urls.update(|m| {
                                    m.insert(img_id, url);
                                });
                            }
                        });
                    }
                }
            });
        }
        _ => {
            lightbox_index.set(None);
            page_images.set(Vec::new());
        }
    });

    // Splits the active text block at the caret and inserts an inline image or
    // command block directly into the note document.
    let insert_inline_block = move |kind: BlockKind| {
        let block_key = next_block_key.get_value();
        let after_key = block_key + 1;
        next_block_key.set_value(after_key + 1);
        let caret = active_caret.get_value();
        blocks.update(|bs| {
            let target_idx = caret
                .and_then(|(k, _, _)| bs.iter().position(|b| b.key == k))
                .or_else(|| {
                    bs.iter()
                        .rposition(|b| matches!(b.kind, BlockKind::Text(_)))
                });
            if let Some(idx) = target_idx {
                let existing = match &bs[idx].kind {
                    BlockKind::Text(t) => t.clone(),
                    BlockKind::Image(_) | BlockKind::Code(_) => String::new(),
                };
                let (start, end) = caret
                    .filter(|(k, _, _)| *k == bs[idx].key)
                    .map(|(_, s, e)| (s, e))
                    .unwrap_or((existing.len(), existing.len()));
                let byte_start = utf16_to_byte_idx(&existing, start);
                let byte_end = utf16_to_byte_idx(&existing, end);
                let before = existing[..byte_start].to_owned();
                let after = existing[byte_end..].to_owned();
                bs[idx].kind = BlockKind::Text(before);
                bs.insert(
                    idx + 1,
                    EditorBlock {
                        key: block_key,
                        kind,
                    },
                );
                bs.insert(
                    idx + 2,
                    EditorBlock {
                        key: after_key,
                        kind: BlockKind::Text(after),
                    },
                );
            } else {
                bs.push(EditorBlock {
                    key: block_key,
                    kind,
                });
                bs.push(EditorBlock {
                    key: after_key,
                    kind: BlockKind::Text(String::new()),
                });
            }
        });
        let joined = blocks.with_untracked(|bs| join_body_blocks(bs));
        draft_body.set(joined);
        active_caret.set_value(Some((after_key, 0, 0)));
    };

    // Paste images or detected shell commands straight into the active note.
    let _paste = window_event_listener(leptos::ev::paste, move |ev| {
        let Stage::Editor { id, .. } = stage.get_untracked() else {
            return;
        };
        let Ok(ev) = ev.dyn_into::<web_sys::ClipboardEvent>() else {
            return;
        };
        let Some(data) = ev.clipboard_data() else {
            return;
        };
        let images: Vec<web_sys::File> = data
            .files()
            .map(|files| {
                (0..files.length())
                    .filter_map(|i| files.item(i))
                    .filter(|f| f.type_().starts_with("image/"))
                    .collect()
            })
            .unwrap_or_default();

        if !images.is_empty() {
            ev.prevent_default();
            spawn_local(async move {
                for file in images {
                    let mime = file.type_();
                    let mime = if mime.is_empty() {
                        "image/png".to_string()
                    } else {
                        mime
                    };
                    if let Ok(buf) = JsFuture::from(file.array_buffer()).await {
                        let bytes = js_sys::Uint8Array::new(&buf).to_vec();
                        match api::page_image_add_bytes(&id, &mime, &bytes).await {
                            Ok(img) => {
                                let url = data_url(&bytes, &img.mime);
                                image_urls.update(|m| {
                                    m.insert(img.id.clone(), url);
                                });
                                page_images.update(|list| list.push(img.clone()));
                                insert_inline_block(BlockKind::Image(img.id));
                                dirty.set(true);
                                flush_save();
                                error.set(None);
                            }
                            Err(e) => error.set(Some(e.message)),
                        }
                    }
                }
            });
            return;
        }

        // Only auto-format commands when pasting into a note body text block
        // (never inside the title, category input, or an existing command block).
        let is_body_textarea = ev
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|el| el.class_list().contains("notes-win__body"));
        if !is_body_textarea {
            return;
        }
        if let Ok(text) = data.get_data("text/plain") {
            if let Some(cmd) = detect_pasted_command(&text) {
                ev.prevent_default();
                insert_inline_block(BlockKind::Code(cmd));
                schedule_save();
            }
        }
    });

    let lightbox_items = Memo::new(move |_| {
        let urls = image_urls.get();
        let title = draft_title.get();
        page_images
            .get()
            .into_iter()
            .enumerate()
            .filter_map(|(idx, img)| {
                let src = urls.get(&img.id)?.clone();
                let label = if title.trim().is_empty() {
                    format!("Image {}", idx + 1)
                } else {
                    format!("{} — {}", title.trim(), idx + 1)
                };
                Some(LightboxItem {
                    id: img.id,
                    src,
                    label,
                })
            })
            .collect::<Vec<_>>()
    });

    // Project rows for Step 1: every active project + "All notes" at the end.
    let project_choices = Memo::new(move |_| {
        let q = project_query.get().trim().to_lowercase();
        let all_pages = pages.get();
        let mut rows: Vec<(Option<String>, Option<String>, usize)> = projects
            .get()
            .into_iter()
            .filter(|p| q.is_empty() || p.name.to_lowercase().contains(&q))
            .map(|p| {
                let count = all_pages
                    .iter()
                    .filter(|pg| pg.project.as_deref() == Some(p.name.as_str()))
                    .count();
                (Some(p.name), p.color, count)
            })
            .collect();
        let all_label = i18n.translator().text(key::NOTES_ALL).to_lowercase();
        if q.is_empty() || all_label.contains(&q) {
            rows.push((None, None, all_pages.len()));
        }
        rows
    });

    // Distinct categories across all pages, for the editor datalist suggestions.
    let all_categories = Memo::new(move |_| {
        let mut cats: Vec<String> = Vec::new();
        pages.with(|list| {
            for p in list {
                if let Some(c) = p.category.as_ref() {
                    if !cats.iter().any(|existing| existing.eq_ignore_ascii_case(c)) {
                        cats.push(c.clone());
                    }
                }
            }
        });
        cats.sort_by_key(|c| c.to_lowercase());
        cats
    });

    // Distinct categories present in the active project (or all pages) for Step 2 filter pills.
    let stage_categories = Memo::new(move |_| {
        let proj = match stage.get() {
            Stage::Notes(p) => p,
            _ => None,
        };
        let mut cats: Vec<String> = Vec::new();
        pages.with(|list| {
            for p in list {
                if !proj
                    .as_ref()
                    .is_none_or(|want| p.project.as_ref() == Some(want))
                {
                    continue;
                }
                if let Some(c) = p.category.as_ref() {
                    if !cats.iter().any(|existing| existing.eq_ignore_ascii_case(c)) {
                        cats.push(c.clone());
                    }
                }
            }
        });
        cats.sort_by_key(|c| c.to_lowercase());
        cats
    });

    // Notes list for Step 2, filtered by the selected project, category pill, and search query.
    let filtered_notes = Memo::new(move |_| {
        let proj = match stage.get() {
            Stage::Notes(p) => p,
            _ => None,
        };
        let cat = selected_category.get();
        let q = note_query.get().trim().to_lowercase();
        pages.with(|list| {
            list.iter()
                .filter(|p| {
                    proj.as_ref()
                        .is_none_or(|want| p.project.as_ref() == Some(want))
                })
                .filter(|p| {
                    cat.as_ref().is_none_or(|want| {
                        p.category
                            .as_deref()
                            .is_some_and(|c| c.eq_ignore_ascii_case(want))
                    })
                })
                .filter(|p| {
                    q.is_empty()
                        || p.title.to_lowercase().contains(&q)
                        || p.body.to_lowercase().contains(&q)
                        || p.category
                            .as_deref()
                            .is_some_and(|c| c.to_lowercase().contains(&q))
                })
                .cloned()
                .collect::<Vec<_>>()
        })
    });

    // Global keyboard choreography for all 3 stages.
    let _keydown = window_event_listener(leptos::ev::keydown, move |ev: web_sys::KeyboardEvent| {
        if ev.is_composing() || lightbox_index.get_untracked().is_some() {
            return;
        }
        let primary = has_mod(ev.meta_key(), ev.ctrl_key(), os);
        let key_name = ev.key();

        if key_name == "Escape" {
            ev.prevent_default();
            close_window();
            return;
        }

        if primary && !ev.alt_key() && ev.shift_key() {
            match key_name.to_ascii_lowercase().as_str() {
                "p" => {
                    if matches!(stage.get_untracked(), Stage::Editor { .. }) {
                        ev.prevent_default();
                        toggle_pin();
                        return;
                    }
                }
                "backspace" => {
                    if matches!(stage.get_untracked(), Stage::Editor { .. }) {
                        ev.prevent_default();
                        delete_current();
                        return;
                    }
                }
                _ => {}
            }
        }

        if primary && !ev.alt_key() && !ev.shift_key() {
            match key_name.to_ascii_lowercase().as_str() {
                "p" => {
                    ev.prevent_default();
                    open_projects_stage();
                    return;
                }
                "n" => {
                    ev.prevent_default();
                    let (proj, cat) = match stage.get_untracked() {
                        Stage::Projects => (
                            project_choices
                                .get_untracked()
                                .get(project_cursor.get_untracked())
                                .and_then(|(p, _, _)| p.clone()),
                            None,
                        ),
                        Stage::Notes(p) => (p, selected_category.get_untracked()),
                        Stage::Editor { from_project, .. } => {
                            (draft_project.get_untracked().or(from_project), None)
                        }
                    };
                    create_new_in(proj, cat);
                    return;
                }
                "b" => {
                    if let Stage::Editor { from_project, .. } = stage.get_untracked() {
                        ev.prevent_default();
                        open_notes_stage(from_project);
                        return;
                    }
                }
                "t" => {
                    if matches!(stage.get_untracked(), Stage::Editor { .. }) {
                        ev.prevent_default();
                        if let Some(el) = category_ref.get() {
                            let _ = el.focus();
                        }
                        return;
                    }
                }
                _ => {}
            }
        }

        match stage.get_untracked() {
            Stage::Projects => {
                let len = project_choices.with_untracked(Vec::len);
                if key_name == "ArrowDown" && len > 0 {
                    ev.prevent_default();
                    project_cursor.update(|c| *c = (*c + 1) % len);
                } else if key_name == "ArrowUp" && len > 0 {
                    ev.prevent_default();
                    project_cursor.update(|c| *c = (*c + len - 1) % len);
                } else if key_name == "Enter" && len > 0 {
                    ev.prevent_default();
                    if let Some((proj, _, _)) = project_choices
                        .get_untracked()
                        .get(project_cursor.get_untracked())
                    {
                        open_notes_stage(proj.clone());
                    }
                }
            }
            Stage::Notes(proj) => {
                let len = filtered_notes.with_untracked(Vec::len);
                if key_name == "ArrowDown" && len > 0 {
                    ev.prevent_default();
                    note_cursor.update(|c| *c = (*c + 1) % len);
                } else if key_name == "ArrowUp" && len > 0 {
                    ev.prevent_default();
                    note_cursor.update(|c| *c = (*c + len - 1) % len);
                } else if key_name == "Enter" {
                    ev.prevent_default();
                    if let Some(page) = filtered_notes
                        .get_untracked()
                        .get(note_cursor.get_untracked())
                        .cloned()
                    {
                        open_note(page, proj);
                    } else if len == 0 {
                        create_new_in(proj, selected_category.get_untracked());
                    }
                } else if key_name == "Tab" {
                    let cats = stage_categories.get_untracked();
                    if !cats.is_empty() {
                        ev.prevent_default();
                        let choices: Vec<Option<String>> = std::iter::once(None)
                            .chain(cats.into_iter().map(Some))
                            .collect();
                        let cur = selected_category.get_untracked();
                        let idx = choices.iter().position(|c| c == &cur).unwrap_or(0);
                        selected_category.set(choices[(idx + 1) % choices.len()].clone());
                        note_cursor.set(0);
                    }
                } else if key_name == "Backspace" && note_query.get_untracked().is_empty() {
                    // Empty search + Backspace steps back to Projects.
                    ev.prevent_default();
                    open_projects_stage();
                }
            }
            Stage::Editor { .. } => {}
        }
    });

    let active_pinned = Signal::derive(move || {
        let Some(id) = active_editor_id.get() else {
            return false;
        };
        pages.with(|list| {
            list.iter()
                .find(|p| p.id == id)
                .is_some_and(|p| p.pinned_at.is_some())
        })
    });

    let hint_key = if os == Os::Macos {
        key::NOTES_HINT_MAC
    } else {
        key::NOTES_HINT_OTHER
    };
    let k_new = if os == Os::Macos { "⌘N" } else { "Ctrl+N" };
    let k_projects = if os == Os::Macos { "⌘P" } else { "Ctrl+P" };
    let k_back = if os == Os::Macos { "⌘B" } else { "Ctrl+B" };
    let k_pin = if os == Os::Macos {
        "⌘⇧P"
    } else {
        "Ctrl+⇧+P"
    };
    let k_del = if os == Os::Macos {
        "⌘⇧⌫"
    } else {
        "Ctrl+⇧+⌫"
    };

    view! {
        <div class="notes-win">
            <div class="notes-win__panel">
                {move || match stage.get() {
                    Stage::Projects => view! {
                        <div class="notes-win__step">
                            <div class="notes-win__bar" data-tauri-drag-region="">
                                <span class="notes-win__crumb">{i18n.text(key::NOTES_PROJECTS_LABEL)}</span>
                                <div class="notes-win__bar-right">
                                    <Button on_click=move |()| create_new_in(None, None)>
                                        <span>{i18n.text(key::NOTES_NEW)}</span>
                                        <Kbd keys=caps(&[k_new]) />
                                    </Button>
                                    <Button variant=Variant::Quiet on_click=move |()| close_window()>
                                        <span>{i18n.text(key::COMMON_CLOSE)}</span>
                                        <Kbd keys=caps(&["Esc"]) />
                                    </Button>
                                </div>
                            </div>

                            <div class="notes-win__search-box">
                                <input
                                    node_ref=project_search_ref
                                    class="notes-win__search-input"
                                    type="search"
                                    placeholder=i18n.text(key::NOTES_PROJECTS_LABEL)
                                    aria-label=i18n.text(key::NOTES_PROJECTS_LABEL)
                                    use:bind_text=Signal::derive(move || project_query.get())
                                    on:input=move |ev| {
                                        project_query.set(event_target_value(&ev));
                                        project_cursor.set(0);
                                    }
                                />
                            </div>

                            <div class="notes-win__scroll" role="listbox">
                                {move || {
                                    let rows = project_choices.get();
                                    let all_text = i18n.translator().text(key::NOTES_ALL).to_owned();
                                    view! {
                                        <div class="notes-win__rows">
                                            {rows.into_iter().enumerate().map(|(idx, (proj_opt, color, count))| {
                                                let proj_click = proj_opt.clone();
                                                let label = proj_opt.unwrap_or_else(|| all_text.clone());
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="notes-win__row"
                                                        role="option"
                                                        aria-selected=move || (project_cursor.get() == idx).to_string()
                                                        on:mouseenter=move |_| project_cursor.set(idx)
                                                        on:click=move |_| open_notes_stage(proj_click.clone())
                                                    >
                                                        <span class="notes-win__row-main">
                                                            {color.map(|c| view! {
                                                                <ProjectDot color=c />
                                                            })}
                                                            <span class="notes-win__row-title">{label}</span>
                                                        </span>
                                                        <span class="notes-win__row-end">
                                                            <span class="notes-win__row-count">{count}</span>
                                                            <Show when=move || project_cursor.get() == idx>
                                                                <Kbd keys=caps(&["↵"]) />
                                                            </Show>
                                                        </span>
                                                    </button>
                                                }
                                            }).collect_view()}
                                        </div>
                                    }
                                }}
                            </div>

                            <div class="notes-win__footer">
                                <span class="notes-win__hint">{i18n.text(hint_key)}</span>
                            </div>
                        </div>
                    }.into_any(),

                    Stage::Notes(selected_proj) => {
                        let proj_for_new = selected_proj.clone();
                        let proj_for_open = selected_proj.clone();
                        let heading = selected_proj
                            .clone()
                            .unwrap_or_else(|| i18n.translator().text(key::NOTES_ALL).to_owned());
                        let heading_color = selected_proj
                            .as_ref()
                            .and_then(|name| project_colors.get_untracked().get(name).cloned());
                        view! {
                            <div class="notes-win__step">
                                <div class="notes-win__bar" data-tauri-drag-region="">
                                    <div class="notes-win__bar-left">
                                        <Button
                                            variant=Variant::Quiet
                                            on_click=move |()| open_projects_stage()
                                        >
                                            <span>{"← "} {i18n.text(key::INBOX_NAV_PROJECTS)}</span>
                                            <Kbd keys=caps(&[k_projects]) />
                                        </Button>
                                        <span class="notes-win__crumb">
                                            {heading_color.map(|c| view! {
                                                <ProjectDot color=c />
                                            })}
                                            <span class="notes-win__crumb-text">{heading}</span>
                                        </span>
                                    </div>
                                    <div class="notes-win__bar-right">
                                        <Button on_click=move |()| create_new_in(proj_for_new.clone(), selected_category.get_untracked())>
                                            <span>{i18n.text(key::NOTES_NEW)}</span>
                                            <Kbd keys=caps(&[k_new]) />
                                        </Button>
                                        <Button variant=Variant::Quiet on_click=move |()| close_window()>
                                            <span>{i18n.text(key::COMMON_CLOSE)}</span>
                                            <Kbd keys=caps(&["Esc"]) />
                                        </Button>
                                    </div>
                                </div>

                                <div class="notes-win__search-box">
                                    <input
                                        node_ref=note_search_ref
                                        class="notes-win__search-input"
                                        type="search"
                                        placeholder=i18n.text(key::NOTES_SEARCH)
                                        aria-label=i18n.text(key::NOTES_SEARCH)
                                        use:bind_text=Signal::derive(move || note_query.get())
                                        on:input=move |ev| {
                                            note_query.set(event_target_value(&ev));
                                            note_cursor.set(0);
                                        }
                                    />
                                </div>

                                <Show when=move || !stage_categories.with(Vec::is_empty)>
                                    <div
                                        class="notes-win__cats"
                                        role="tablist"
                                        aria-label=i18n.text(key::NOTES_CATEGORY_FILTER)
                                    >
                                        <button
                                            type="button"
                                            class="notes-win__cat-chip"
                                            role="tab"
                                            aria-selected=move || selected_category.get().is_none().to_string()
                                            on:click=move |_| {
                                                selected_category.set(None);
                                                note_cursor.set(0);
                                            }
                                        >
                                            {i18n.text(key::NOTES_ALL)}
                                        </button>
                                        <For
                                            each=move || stage_categories.get()
                                            key=|c| c.clone()
                                            children=move |cat| {
                                                let cat_sel = cat.clone();
                                                let cat_click = cat.clone();
                                                view! {
                                                    <button
                                                        type="button"
                                                        class="notes-win__cat-chip"
                                                        role="tab"
                                                        aria-selected=move || (selected_category.get().as_deref() == Some(cat_sel.as_str())).to_string()
                                                        on:click=move |_| {
                                                            selected_category.set(Some(cat_click.clone()));
                                                            note_cursor.set(0);
                                                        }
                                                    >
                                                        {cat}
                                                    </button>
                                                }
                                            }
                                        />
                                    </div>
                                </Show>

                                <div class="notes-win__scroll" role="listbox">
                                    {move || {
                                        let list = filtered_notes.get();
                                        let from_proj = proj_for_open.clone();
                                        if list.is_empty() {
                                            let create_proj = from_proj.clone();
                                            view! {
                                                <div class="notes-win__blank">
                                                    <p class="notes-win__blank-text">{i18n.text(key::NOTES_EMPTY)}</p>
                                                    <Button
                                                        variant=Variant::Primary
                                                        on_click=move |()| create_new_in(create_proj.clone(), selected_category.get_untracked())
                                                    >
                                                        <span>{i18n.text(key::NOTES_NEW)}</span>
                                                        <Kbd keys=caps(&[k_new]) />
                                                    </Button>
                                                </div>
                                            }.into_any()
                                        } else {
                                            let untitled = i18n.translator().text(key::NOTES_UNTITLED).to_owned();
                                            let colors = project_colors.get();
                                            view! {
                                                <div class="notes-win__rows">
                                                    {list.into_iter().enumerate().map(|(idx, page)| {
                                                        let page_click = page.clone();
                                                        let open_from = from_proj.clone();
                                                        let title_text = if page.title.trim().is_empty() {
                                                            untitled.clone()
                                                        } else {
                                                            page.title.clone()
                                                        };
                                                        let preview = excerpt(&page.body);
                                                        let pinned = page.pinned_at.is_some();
                                                        let cat_badge = page.category.clone();
                                                        let show_proj = from_proj.is_none();
                                                        let p_name = show_proj.then(|| page.project.clone()).flatten();
                                                        let p_color = p_name.as_ref().and_then(|n| colors.get(n).cloned());
                                                        view! {
                                                            <button
                                                                type="button"
                                                                class="notes-win__row notes-win__row--note"
                                                                role="option"
                                                                aria-selected=move || (note_cursor.get() == idx).to_string()
                                                                on:mouseenter=move |_| note_cursor.set(idx)
                                                                on:click=move |_| open_note(page_click.clone(), open_from.clone())
                                                            >
                                                                <div class="notes-win__item-head">
                                                                    <span class="notes-win__row-main">
                                                                        <span class="notes-win__row-title">{title_text}</span>
                                                                        {cat_badge.map(|c| view! {
                                                                            <span class="notes-win__cat-badge">{c}</span>
                                                                        })}
                                                                    </span>
                                                                    <span class="notes-win__row-end">
                                                                        {pinned.then(|| view! {
                                                                            <span class="notes-win__pin" aria-hidden="true">"★"</span>
                                                                        })}
                                                                        <Show when=move || note_cursor.get() == idx>
                                                                            <Kbd keys=caps(&["↵"]) />
                                                                        </Show>
                                                                    </span>
                                                                </div>
                                                                {(!preview.is_empty()).then(|| view! {
                                                                    <div class="notes-win__item-body">{preview}</div>
                                                                })}
                                                                {p_name.map(|n| view! {
                                                                    <div class="notes-win__item-meta">
                                                                        {p_color.map(|c| view! {
                                                                            <ProjectDot color=c />
                                                                        })}
                                                                        <span>{n}</span>
                                                                    </div>
                                                                })}
                                                            </button>
                                                        }
                                                    }).collect_view()}
                                                </div>
                                            }.into_any()
                                        }
                                    }}
                                </div>

                                <div class="notes-win__footer">
                                    <span class="notes-win__hint">{i18n.text(hint_key)}</span>
                                </div>
                            </div>
                        }.into_any()
                    }

                    Stage::Editor { from_project, .. } => {
                        let back_proj = from_project.clone();
                        let back_label = from_project
                            .clone()
                            .unwrap_or_else(|| i18n.translator().text(key::NOTES_ALL).to_owned());
                        let back_color = from_project
                            .as_ref()
                            .and_then(|name| project_colors.get_untracked().get(name).cloned());
                        view! {
                            <div class="notes-win__step">
                                <div class="notes-win__bar" data-tauri-drag-region="">
                                    <div class="notes-win__bar-left">
                                        <Button
                                            variant=Variant::Quiet
                                            on_click=move |()| open_notes_stage(back_proj.clone())
                                        >
                                            <span>{"← "}</span>
                                            {back_color.map(|c| view! { <ProjectDot color=c /> })}
                                            <span class="notes-win__crumb-text">{back_label}</span>
                                            <Kbd keys=caps(&[k_back]) />
                                        </Button>
                                    </div>
                                    <div class="notes-win__bar-right">
                                        <Button variant=Variant::Quiet on_click=move |()| toggle_pin()>
                                            <span>
                                                {move || if active_pinned.get() {
                                                    i18n.text(key::NOTES_UNPIN)
                                                } else {
                                                    i18n.text(key::NOTES_PIN)
                                                }}
                                            </span>
                                            <Kbd keys=caps(&[k_pin]) />
                                        </Button>
                                        <Button variant=Variant::Quiet on_click=move |()| delete_current()>
                                            <span>{i18n.text(key::NOTES_DELETE)}</span>
                                            <Kbd keys=caps(&[k_del]) />
                                        </Button>
                                        <Button variant=Variant::Quiet on_click=move |()| close_window()>
                                            <span>{i18n.text(key::COMMON_CLOSE)}</span>
                                            <Kbd keys=caps(&["Esc"]) />
                                        </Button>
                                    </div>
                                </div>

                                {move || error.get().map(|msg| view! {
                                    <p class="status notes-win__error" data-state="error" role="alert">{msg}</p>
                                })}

                                <div class="notes-win__canvas">
                                    <input
                                        node_ref=title_ref
                                        class="notes-win__title"
                                        placeholder=i18n.text(key::NOTES_TITLE_PLACEHOLDER)
                                        aria-label=i18n.text(key::NOTES_TITLE_PLACEHOLDER)
                                        use:bind_text=Signal::derive(move || draft_title.get())
                                        on:input=move |ev| {
                                            draft_title.set(event_target_value(&ev));
                                            schedule_save();
                                        }
                                        on:keydown=move |ev: web_sys::KeyboardEvent| {
                                            if ev.key() == "Enter" && !ev.is_composing() {
                                                ev.prevent_default();
                                                if let Some(el) = body_ref.get() {
                                                    let _ = el.focus();
                                                }
                                            }
                                        }
                                    />
                                    <div class="notes-win__cat-row">
                                        <input
                                            node_ref=category_ref
                                            class="notes-win__cat-input"
                                            maxlength="24"
                                            list="notes-cat-list"
                                            placeholder=i18n.text(key::NOTES_CATEGORY_PLACEHOLDER)
                                            aria-label=i18n.text(key::NOTES_CATEGORY_PLACEHOLDER)
                                            use:bind_text=Signal::derive(move || draft_category.get())
                                            on:input=move |ev| {
                                                draft_category.set(event_target_value(&ev));
                                                schedule_save();
                                            }
                                            on:blur=move |_| flush_save()
                                            on:keydown=move |ev: web_sys::KeyboardEvent| {
                                                if ev.key() == "Enter" && !ev.is_composing() {
                                                    ev.prevent_default();
                                                    if let Some(el) = body_ref.get() {
                                                        let _ = el.focus();
                                                    }
                                                }
                                            }
                                        />
                                        <datalist id="notes-cat-list">
                                            <For
                                                each=move || all_categories.get()
                                                key=|c| c.clone()
                                                children=move |cat| view! { <option value=cat /> }
                                            />
                                        </datalist>
                                    </div>
                                    <div class="notes-win__doc">
                                        <For
                                            each=move || blocks.get()
                                            key=|b| b.key
                                            children=move |block| {
                                                let block_key = block.key;
                                                match block.kind {
                                                    BlockKind::Text(_) => {
                                                        let is_first = blocks.with_untracked(|bs| {
                                                            bs.first().is_some_and(|b| b.key == block_key)
                                                        });
                                                        let text_sig = Signal::derive(move || {
                                                            blocks.with(|bs| {
                                                                bs.iter()
                                                                    .find(|b| b.key == block_key)
                                                                    .and_then(|b| match &b.kind {
                                                                        BlockKind::Text(t) => Some(t.clone()),
                                                                        BlockKind::Image(_) | BlockKind::Code(_) => None,
                                                                    })
                                                                    .unwrap_or_default()
                                                            })
                                                        });
                                                        let rows = move || {
                                                            let only_one = blocks.with(|bs| bs.len() == 1);
                                                            let lines = text_sig.with(|t| t.split('\n').count());
                                                            if only_one {
                                                                lines.max(8)
                                                            } else {
                                                                lines.max(1)
                                                            }
                                                        };
                                                        let track_caret = move |ev: web_sys::Event| {
                                                            if let Some(ta) = ev
                                                                .target()
                                                                .and_then(|t| t.dyn_into::<web_sys::HtmlTextAreaElement>().ok())
                                                            {
                                                                let s = ta.selection_start().ok().flatten().unwrap_or(0) as usize;
                                                                let e = ta.selection_end().ok().flatten().unwrap_or(s as u32) as usize;
                                                                active_caret.set_value(Some((block_key, s, e)));
                                                            }
                                                        };
                                                        let placeholder = move || {
                                                            if is_first && blocks.with(|bs| bs.len() == 1) {
                                                                i18n.translator().text(key::NOTES_BODY_PLACEHOLDER)
                                                            } else {
                                                                ""
                                                            }
                                                        };
                                                        view! {
                                                            <textarea
                                                                node_ref=body_ref
                                                                class="notes-win__body"
                                                                rows=rows
                                                                placeholder=placeholder
                                                                aria-label=i18n.text(key::NOTES_BODY_PLACEHOLDER)
                                                                use:bind_text=text_sig
                                                                on:focus=move |ev| {
                                                                    track_caret(ev.unchecked_into());
                                                                }
                                                                on:click=move |ev| {
                                                                    track_caret(ev.unchecked_into());
                                                                }
                                                                on:keyup=move |ev| {
                                                                    track_caret(ev.unchecked_into());
                                                                }
                                                                on:input=move |ev| {
                                                                    let val = event_target_value(&ev);
                                                                    track_caret(ev.unchecked_into());
                                                                    let mut expanded = false;
                                                                    if val.contains("```") {
                                                                        let mut k = next_block_key.get_value();
                                                                        let sub = parse_body_blocks(&val, &mut k);
                                                                        if sub.len() > 1 {
                                                                            next_block_key.set_value(k);
                                                                            blocks.update(|bs| {
                                                                                if let Some(pos) = bs.iter().position(|b| b.key == block_key) {
                                                                                    bs.splice(pos..=pos, sub);
                                                                                }
                                                                            });
                                                                            expanded = true;
                                                                        }
                                                                    }
                                                                    if !expanded {
                                                                        blocks.update(|bs| {
                                                                            if let Some(slot) = bs.iter_mut().find(|b| b.key == block_key) {
                                                                                slot.kind = BlockKind::Text(val);
                                                                            }
                                                                        });
                                                                    }
                                                                    let joined = blocks.with_untracked(|bs| join_body_blocks(bs));
                                                                    draft_body.set(joined);
                                                                    schedule_save();
                                                                }
                                                                on:blur=move |_| flush_save()
                                                            />
                                                        }.into_any()
                                                    }
                                                    BlockKind::Image(img_id) => {
                                                        let id_open = img_id.clone();
                                                        let id_del = img_id.clone();
                                                        let id_src = img_id.clone();
                                                        view! {
                                                            <figure class="notes-win__inline-img">
                                                                <button
                                                                    type="button"
                                                                    class="notes-win__inline-img-btn"
                                                                    on:click=move |_| {
                                                                        let items = lightbox_items.get_untracked();
                                                                        if let Some(pos) = items.iter().position(|x| x.id == id_open) {
                                                                            lightbox_index.set(Some(pos));
                                                                        }
                                                                    }
                                                                >
                                                                    {move || image_urls.with(|m| m.get(&id_src).cloned()).map(|src| view! {
                                                                        <img class="notes-win__inline-img-el" src=src alt="" />
                                                                    })}
                                                                </button>
                                                                <button
                                                                    type="button"
                                                                    class="notes-win__img-remove"
                                                                    aria-label=i18n.text(key::NOTES_DELETE)
                                                                    on:click=move |ev| {
                                                                        ev.stop_propagation();
                                                                        let remove_id = id_del.clone();
                                                                        blocks.update(|bs| {
                                                                            if let Some(pos) = bs.iter().position(|b| b.key == block_key) {
                                                                                bs.remove(pos);
                                                                                // Merge adjacent text blocks left around the removed image.
                                                                                if pos > 0 && pos < bs.len() {
                                                                                    if let (BlockKind::Text(left), BlockKind::Text(right)) = (bs[pos - 1].kind.clone(), bs[pos].kind.clone()) {
                                                                                        let merged = if left.is_empty() {
                                                                                            right
                                                                                        } else if right.is_empty() {
                                                                                            left
                                                                                        } else {
                                                                                            format!("{left}\n{right}")
                                                                                        };
                                                                                        bs[pos - 1].kind = BlockKind::Text(merged);
                                                                                        bs.remove(pos);
                                                                                    }
                                                                                }
                                                                            }
                                                                        });
                                                                        let joined = blocks.with_untracked(|bs| join_body_blocks(bs));
                                                                        draft_body.set(joined);
                                                                        dirty.set(true);
                                                                        flush_save();
                                                                        spawn_local(async move {
                                                                            if api::page_image_remove(&remove_id).await.is_ok() {
                                                                                page_images.update(|list| list.retain(|i| i.id != remove_id));
                                                                                image_urls.update(|m| { m.remove(&remove_id); });
                                                                            }
                                                                        });
                                                                    }
                                                                >
                                                                    "×"
                                                                </button>
                                                            </figure>
                                                        }.into_any()
                                                    }
                                                    BlockKind::Code(_) => {
                                                        let code_sig = Signal::derive(move || {
                                                            blocks.with(|bs| {
                                                                bs.iter()
                                                                    .find(|b| b.key == block_key)
                                                                    .and_then(|b| match &b.kind {
                                                                        BlockKind::Code(c) => Some(c.clone()),
                                                                        BlockKind::Text(_) | BlockKind::Image(_) => None,
                                                                    })
                                                                    .unwrap_or_default()
                                                            })
                                                        });
                                                        let code_rows = move || {
                                                            code_sig.with(|c| c.split('\n').count().max(1))
                                                        };
                                                        view! {
                                                            <div class="notes-win__code">
                                                                <textarea
                                                                    class="notes-win__code-input"
                                                                    rows=code_rows
                                                                    spellcheck="false"
                                                                    aria-label=i18n.text(key::INBOX_HELP_COPY)
                                                                    use:bind_text=code_sig
                                                                    on:input=move |ev| {
                                                                        let val = event_target_value(&ev);
                                                                        blocks.update(|bs| {
                                                                            if let Some(slot) = bs.iter_mut().find(|b| b.key == block_key) {
                                                                                slot.kind = BlockKind::Code(val);
                                                                            }
                                                                        });
                                                                        let joined = blocks.with_untracked(|bs| join_body_blocks(bs));
                                                                        draft_body.set(joined);
                                                                        schedule_save();
                                                                    }
                                                                    on:blur=move |_| flush_save()
                                                                />
                                                                <div class="notes-win__code-actions">
                                                                    <button
                                                                        type="button"
                                                                        class="notes-win__code-copy"
                                                                        class:is-copied=move || copied_block.get() == Some(block_key)
                                                                        on:click=move |ev| {
                                                                            ev.stop_propagation();
                                                                            let text = code_sig.get_untracked();
                                                                            spawn_local(async move {
                                                                                if copy_text(&text).await {
                                                                                    copied_block.set(Some(block_key));
                                                                                    let timer = Timeout::new(1500, move || {
                                                                                        if copied_block.get_untracked() == Some(block_key) {
                                                                                            copied_block.set(None);
                                                                                        }
                                                                                    });
                                                                                    copy_timer.set_value(Some(timer));
                                                                                }
                                                                            });
                                                                        }
                                                                    >
                                                                        {move || if copied_block.get() == Some(block_key) {
                                                                            i18n.text(key::INBOX_TOAST_COPIED)
                                                                        } else {
                                                                            i18n.text(key::INBOX_HELP_COPY)
                                                                        }}
                                                                    </button>
                                                                    <button
                                                                        type="button"
                                                                        class="notes-win__code-remove"
                                                                        aria-label=i18n.text(key::NOTES_DELETE)
                                                                        on:click=move |ev| {
                                                                            ev.stop_propagation();
                                                                            blocks.update(|bs| {
                                                                                if let Some(pos) = bs.iter().position(|b| b.key == block_key) {
                                                                                    bs.remove(pos);
                                                                                    if pos > 0 && pos < bs.len() {
                                                                                        if let (BlockKind::Text(left), BlockKind::Text(right)) = (bs[pos - 1].kind.clone(), bs[pos].kind.clone()) {
                                                                                            let merged = if left.is_empty() {
                                                                                                right
                                                                                            } else if right.is_empty() {
                                                                                                left
                                                                                            } else {
                                                                                                format!("{left}\n{right}")
                                                                                            };
                                                                                            bs[pos - 1].kind = BlockKind::Text(merged);
                                                                                            bs.remove(pos);
                                                                                        }
                                                                                    }
                                                                                }
                                                                            });
                                                                            let joined = blocks.with_untracked(|bs| join_body_blocks(bs));
                                                                            draft_body.set(joined);
                                                                            dirty.set(true);
                                                                            flush_save();
                                                                        }
                                                                    >
                                                                        "×"
                                                                    </button>
                                                                </div>
                                                            </div>
                                                        }.into_any()
                                                    }
                                                }
                                            }
                                        />
                                    </div>
                                </div>

                                <div class="notes-win__footer notes-win__footer--split">
                                    <span class="notes-win__status">
                                        {move || if saving.get() {
                                            i18n.text(key::NOTES_SAVING)
                                        } else if dirty.get() {
                                            i18n.text(key::NOTES_UNSAVED)
                                        } else {
                                            i18n.text(key::NOTES_SAVED)
                                        }}
                                    </span>
                                    <span class="notes-win__hint">{i18n.text(hint_key)}</span>
                                </div>
                            </div>
                        }.into_any()
                    }
                }}
            </div>
            <ImageLightbox items=lightbox_items index=lightbox_index i18n=i18n />
        </div>
    }
}
