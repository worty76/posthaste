//! In-app full-size image viewer overlay with zoom and click-and-drag panning.
//! Never launches an external app.

use leptos::html;
use leptos::prelude::*;
use posthaste_i18n::key;

use crate::components::{caps, Button, Kbd, Variant};
use crate::state::I18n;

#[derive(Clone, PartialEq, Eq)]
pub struct LightboxItem {
    pub id: String,
    pub src: String,
    pub label: String,
}

#[derive(Clone, Copy)]
struct DragState {
    start_x: i32,
    start_y: i32,
    scroll_left: i32,
    scroll_top: i32,
    moved: bool,
}

#[component]
pub fn ImageLightbox(
    #[prop(into)] items: Signal<Vec<LightboxItem>>,
    index: RwSignal<Option<usize>>,
    i18n: I18n,
) -> impl IntoView {
    let zoom = RwSignal::new(100u16);
    let panning = RwSignal::new(false);
    let stage_ref = NodeRef::<html::Div>::new();
    let drag = StoredValue::new(Option::<DragState>::None);
    let suppress_click = StoredValue::new(false);

    // Reset zoom and drag state whenever the active image changes or closes.
    Effect::new(move |_| {
        let _ = index.get();
        zoom.set(100);
        panning.set(false);
        drag.set_value(None);
        suppress_click.set_value(false);
    });

    let step = move |delta: isize| {
        let len = items.with_untracked(|v| v.len());
        if len <= 1 {
            return;
        }
        if let Some(cur) = index.get_untracked() {
            let next = ((cur as isize + delta).rem_euclid(len as isize)) as usize;
            index.set(Some(next));
        }
    };

    let _mousemove =
        window_event_listener(leptos::ev::mousemove, move |ev: web_sys::MouseEvent| {
            let Some(mut st) = drag.get_value() else {
                return;
            };
            let dx = ev.client_x() - st.start_x;
            let dy = ev.client_y() - st.start_y;
            if dx.abs() > 3 || dy.abs() > 3 {
                st.moved = true;
                drag.set_value(Some(st));
            }
            if let Some(stage) = stage_ref.get_untracked() {
                stage.set_scroll_left(st.scroll_left - dx);
                stage.set_scroll_top(st.scroll_top - dy);
            }
        });

    let _mouseup = window_event_listener(leptos::ev::mouseup, move |_| {
        if let Some(st) = drag.get_value() {
            suppress_click.set_value(st.moved);
            drag.set_value(None);
            panning.set(false);
        }
    });

    let _keydown = window_event_listener(leptos::ev::keydown, move |ev: web_sys::KeyboardEvent| {
        if index.get_untracked().is_none() {
            return;
        }
        match ev.key().as_str() {
            "Escape" => {
                ev.prevent_default();
                ev.stop_propagation();
                index.set(None);
            }
            "ArrowLeft" => {
                ev.prevent_default();
                ev.stop_propagation();
                step(-1);
            }
            "ArrowRight" => {
                ev.prevent_default();
                ev.stop_propagation();
                step(1);
            }
            "+" | "=" => {
                ev.prevent_default();
                zoom.update(|z| *z = (*z + 50).min(300));
            }
            "-" => {
                ev.prevent_default();
                zoom.update(|z| *z = z.saturating_sub(50).max(100));
            }
            "0" => {
                ev.prevent_default();
                zoom.set(100);
            }
            _ => {}
        }
    });

    view! {
        {move || {
            let i = index.get()?;
            let list = items.get();
            let item = list.get(i)?.clone();
            let total = list.len();
            let counter = (total > 1).then(|| format!("{} / {}", i + 1, total));
            let label = item.label.clone();
            let src = item.src.clone();

            Some(view! {
                <div
                    class="lightbox"
                    role="dialog"
                    aria-modal="true"
                    aria-label=label.clone()
                    on:click=move |_| {
                        if suppress_click.get_value() {
                            suppress_click.set_value(false);
                            return;
                        }
                        index.set(None);
                    }
                >
                    <div class="lightbox__bar" on:click=move |ev| ev.stop_propagation()>
                        <div class="lightbox__meta">
                            <span class="lightbox__title">{label.clone()}</span>
                            {counter.map(|c| view! { <span class="lightbox__count">{c}</span> })}
                        </div>
                        <div class="lightbox__actions">
                            <Button
                                variant=Variant::Quiet
                                on_click=move |()| {
                                    zoom.update(|z| *z = z.saturating_sub(50).max(100));
                                }
                            >
                                "−"
                            </Button>
                            <Button
                                variant=Variant::Quiet
                                on_click=move |()| {
                                    zoom.update(|z| *z = if *z > 100 { 100 } else { 200 });
                                }
                            >
                                {move || format!("{}%", zoom.get())}
                            </Button>
                            <Button
                                variant=Variant::Quiet
                                on_click=move |()| {
                                    zoom.update(|z| *z = (*z + 50).min(300));
                                }
                            >
                                "+"
                            </Button>
                            <Button
                                variant=Variant::Quiet
                                on_click=move |()| index.set(None)
                            >
                                {move || i18n.text(key::COMMON_CLOSE)}
                                <Kbd keys=caps(&["Esc"]) />
                            </Button>
                        </div>
                    </div>

                    <div
                        node_ref=stage_ref
                        class="lightbox__stage"
                        class:is-panning=move || panning.get()
                    >
                        {(total > 1).then(|| view! {
                            <button
                                type="button"
                                class="lightbox__nav lightbox__nav--prev"
                                on:click=move |ev| {
                                    ev.stop_propagation();
                                    step(-1);
                                }
                            >
                                "‹"
                            </button>
                        })}

                        <img
                            class="lightbox__img"
                            data-zoom=move || zoom.get().to_string()
                            draggable="false"
                            src=src
                            alt=label.clone()
                            on:mousedown=move |ev: web_sys::MouseEvent| {
                                if ev.button() != 0 || zoom.get_untracked() <= 100 {
                                    return;
                                }
                                ev.prevent_default();
                                ev.stop_propagation();
                                if let Some(stage) = stage_ref.get_untracked() {
                                    drag.set_value(Some(DragState {
                                        start_x: ev.client_x(),
                                        start_y: ev.client_y(),
                                        scroll_left: stage.scroll_left(),
                                        scroll_top: stage.scroll_top(),
                                        moved: false,
                                    }));
                                    panning.set(true);
                                }
                            }
                            on:click=move |ev| {
                                ev.stop_propagation();
                                if suppress_click.get_value() {
                                    suppress_click.set_value(false);
                                    return;
                                }
                                zoom.update(|z| *z = if *z > 100 { 100 } else { 200 });
                            }
                        />

                        {(total > 1).then(|| view! {
                            <button
                                type="button"
                                class="lightbox__nav lightbox__nav--next"
                                on:click=move |ev| {
                                    ev.stop_propagation();
                                    step(1);
                                }
                            >
                                "›"
                            </button>
                        })}
                    </div>
                </div>
            })
        }}
    }
}
