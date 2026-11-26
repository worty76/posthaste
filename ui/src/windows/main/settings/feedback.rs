//! Quiet feedback & bug-report dialog triggered from the corner of Settings.
//! Opens a pre-filled GitHub issue in the user's browser or copies a Markdown
//! summary; Posthaste itself sends nothing over the network.

use leptos::prelude::*;
use leptos::task::spawn_local;
use posthaste_i18n::key;
use posthaste_model::{AppInfo, FeedbackKind};

use super::Context;
use crate::browser::{self, bind_text};
use crate::components::{Button, Dialog, Segmented, Variant};
use crate::ipc::api;
use crate::logic::feedback::{diagnostics_line, format_markdown};
use crate::state::Message;

#[component]
pub(super) fn FeedbackDialog(
    open: RwSignal<bool>,
    context: Context,
    info: AppInfo,
) -> impl IntoView {
    let i18n = context.i18n;
    let toaster = context.toaster;
    let kind = RwSignal::new(FeedbackKind::Bug);
    let title = RwSignal::new(String::new());
    let details = RwSignal::new(String::new());
    let busy = RwSignal::new(false);
    let info = StoredValue::new(info);

    let reset = move || {
        kind.set(FeedbackKind::Bug);
        title.set(String::new());
        details.set(String::new());
    };
    let close = move |()| {
        open.set(false);
        reset();
    };

    let diag = Signal::derive(move || {
        let lang = i18n.translator().language().code;
        info.with_value(|info| diagnostics_line(&info.version, info.os, &info.session, lang))
    });

    let copy_report = move |()| {
        let lang = i18n.translator().language().code.to_owned();
        let md = info.with_value(|info| {
            format_markdown(
                kind.get_untracked(),
                &title.get_untracked(),
                &details.get_untracked(),
                &info.version,
                info.os,
                &info.session,
                &lang,
            )
        });
        spawn_local(async move {
            if browser::copy_text(&md).await {
                toaster.info(Message::Plain(key::SETTINGS_FEEDBACK_COPIED));
            } else {
                toaster.error(Message::Plain(key::INBOX_TOAST_COPY_FAILED));
            }
        });
    };

    let open_github = move |()| {
        let current_kind = kind.get_untracked();
        let current_title = title.get_untracked();
        let current_details = details.get_untracked();
        busy.set(true);
        spawn_local(async move {
            match api::feedback_open(current_kind, &current_title, &current_details).await {
                Ok(()) => close(()),
                Err(error) => toaster.fail(error),
            }
            busy.set(false);
        });
    };

    let can_submit = Signal::derive(move || title.with(|t| !t.trim().is_empty()));

    view! {
        <Dialog
            open=open
            title=i18n.label(key::SETTINGS_FEEDBACK_TITLE)
            on_close=close
            actions=Box::new(move || view! {
                <Button on_click=close>{i18n.text(key::COMMON_CANCEL)}</Button>
                <Button
                    disabled=Signal::derive(move || !can_submit.get())
                    on_click=copy_report
                >
                    {i18n.text(key::SETTINGS_FEEDBACK_COPY)}
                </Button>
                <Button
                    variant=Variant::Primary
                    busy=busy
                    disabled=Signal::derive(move || !can_submit.get())
                    on_click=open_github
                >
                    {i18n.text(key::SETTINGS_FEEDBACK_OPEN_GITHUB)}
                </Button>
            }.into_any())
        >
            <div class="feedback">
                <Segmented
                    i18n=i18n
                    label=key::SETTINGS_FEEDBACK_KIND
                    value=kind
                    options=vec![
                        (FeedbackKind::Bug, key::SETTINGS_FEEDBACK_BUG),
                        (FeedbackKind::Improvement, key::SETTINGS_FEEDBACK_IMPROVEMENT),
                        (FeedbackKind::Feature, key::SETTINGS_FEEDBACK_FEATURE),
                    ]
                    on_change=move |next| kind.set(next)
                />
                <label class="feedback__field">
                    <span class="feedback__label">{i18n.text(key::SETTINGS_FEEDBACK_SUBJECT)}</span>
                    <input
                        class="field"
                        placeholder=i18n.text(key::SETTINGS_FEEDBACK_SUBJECT_PLACEHOLDER)
                        maxlength="120"
                        use:bind_text=Signal::derive(move || title.get())
                        on:input=move |event| title.set(event_target_value(&event))
                    />
                </label>
                <label class="feedback__field">
                    <span class="feedback__label">{i18n.text(key::SETTINGS_FEEDBACK_DETAILS)}</span>
                    <textarea
                        class="textarea"
                        rows="4"
                        placeholder=i18n.text(key::SETTINGS_FEEDBACK_DETAILS_PLACEHOLDER)
                        use:bind_text=Signal::derive(move || details.get())
                        on:input=move |event| details.set(event_target_value(&event))
                    ></textarea>
                </label>
                <p class="feedback__diag">
                    {i18n.text(key::SETTINGS_FEEDBACK_META_NOTE)} " "
                    <span class="feedback__diag-code">{move || diag.get()}</span>
                </p>
            </div>
        </Dialog>
    }
}
