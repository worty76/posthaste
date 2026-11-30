//! Commands for timeless project notes (`pages`) and the floating Notes window.

use posthaste_core::{Page, PagesSnapshot};
use tauri::{AppHandle, Emitter, State};

use crate::error::AppResult;
use crate::state::AppState;
use crate::windows;

#[tauri::command]
pub fn pages_snapshot(
    state: State<'_, AppState>,
    project: Option<String>,
    search: Option<String>,
) -> AppResult<PagesSnapshot> {
    state.with_db(|db| {
        let pages = db.list_pages(project.as_deref(), search.as_deref())?;
        let last_page_id = db.last_page_id()?;
        Ok(PagesSnapshot {
            pages,
            last_page_id,
        })
    })
}

#[tauri::command]
pub fn page_create(
    app: AppHandle,
    state: State<'_, AppState>,
    title: String,
    body: String,
    project: Option<String>,
    category: Option<String>,
) -> AppResult<Page> {
    let page = state
        .with_db(|db| db.create_page(&title, &body, project.as_deref(), category.as_deref()))?;
    let _ = app.emit("pages-changed", ());
    Ok(page)
}

#[tauri::command]
pub fn page_update(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    title: String,
    body: String,
    project: Option<String>,
    category: Option<String>,
) -> AppResult<Page> {
    let page = state.with_db(|db| {
        db.update_page(&id, &title, &body, project.as_deref(), category.as_deref())
    })?;
    let _ = app.emit("pages-changed", ());
    Ok(page)
}

#[tauri::command]
pub fn page_set_pinned(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    pinned: bool,
) -> AppResult<Page> {
    let page = state.with_db(|db| db.set_page_pinned(&id, pinned))?;
    let _ = app.emit("pages-changed", ());
    Ok(page)
}

#[tauri::command]
pub fn page_delete(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.with_db(|db| db.delete_page(&id))?;
    let _ = app.emit("pages-changed", ());
    Ok(())
}

#[tauri::command]
pub fn page_set_last(state: State<'_, AppState>, id: Option<String>) -> AppResult<()> {
    state.with_db(|db| db.set_last_page_id(id.as_deref()))
}

#[tauri::command]
pub fn notes_dismiss(app: AppHandle) -> AppResult<()> {
    windows::hide_notes(&app, true);
    Ok(())
}

#[tauri::command]
pub fn notes_open(app: AppHandle) -> AppResult<()> {
    windows::show_notes(&app);
    Ok(())
}

#[tauri::command]
pub fn notes_set_compact(app: AppHandle, compact: bool) -> AppResult<()> {
    windows::set_notes_compact(&app, compact);
    Ok(())
}
