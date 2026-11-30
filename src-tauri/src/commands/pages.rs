//! Commands for timeless project notes (`pages`) and the floating Notes window.

use posthaste_core::{Page, PageImage, PagesSnapshot};
use tauri::ipc::{InvokeBody, Request, Response};
use tauri::{AppHandle, State};

use super::pages_changed;
use crate::error::{AppError, AppResult};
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
    pages_changed(&app);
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
    pages_changed(&app);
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
    pages_changed(&app);
    Ok(page)
}

#[tauri::command]
pub fn page_delete(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.with_db(|db| db.delete_page(&id))?;
    pages_changed(&app);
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

#[tauri::command]
pub fn page_images_list(state: State<'_, AppState>, page_id: String) -> AppResult<Vec<PageImage>> {
    state.with_db(|db| db.list_page_images(&page_id))
}

#[tauri::command]
pub fn page_image_add_bytes(
    app: AppHandle,
    state: State<'_, AppState>,
    request: Request<'_>,
) -> AppResult<PageImage> {
    let InvokeBody::Raw(bytes) = request.body() else {
        return Err(AppError::new("bad_request", "Expected image bytes."));
    };
    let header = |key: &str| {
        request
            .headers()
            .get(key)
            .and_then(|v| v.to_str().ok())
            .unwrap_or("")
            .to_string()
    };
    let page_id = header("x-page-id");
    let mime = header("x-mime");
    let img = state.with_db(|db| db.add_page_image(&page_id, &mime, bytes))?;
    pages_changed(&app);
    Ok(img)
}

#[tauri::command]
pub fn page_image_bytes(state: State<'_, AppState>, id: String) -> AppResult<Response> {
    let (_meta, bytes) = state.with_db(|db| db.page_image_bytes(&id))?;
    Ok(Response::new(bytes))
}

#[tauri::command]
pub fn page_image_remove(app: AppHandle, state: State<'_, AppState>, id: String) -> AppResult<()> {
    state.with_db(|db| db.remove_page_image(&id))?;
    pages_changed(&app);
    Ok(())
}
