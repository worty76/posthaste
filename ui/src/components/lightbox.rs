//! In-app full-size image viewer overlay. Never launches an external app.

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

#[component]
pub fn ImageLightbox(
    #[prop(into)] items: Signal<Vec<LightboxItem>>,
    index: RwSignal<Option<usize>>,
    i18n: I18n,
) -> impl IntoView {
    let zoom = RwSignal::new(100u16);

    // Reset zoom whenever the active image changes or the viewer closes.
    Effect::new(move |_| {
        let _ = index.get();
        zoom.set(100);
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
                    on:click=move |_| index.set(None)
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
                                    zoom.update(|z| *z = if *z > 100 { 100 } else { 200 });
                                }
                            >
                                {move || format!("{}%", zoom.get())}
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

                    <div class="lightbox__stage">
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
                            src=src
                            alt=label.clone()
                            on:click=move |ev| {
                                ev.stop_propagation();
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
