use crate::components::ScheduleSection;
use crate::forms::ItemFormDraft;
use crate::services::WebServices;
use crate::store::AppStore;
use dotodo_protocol::{Item, Priority};
use leptos::prelude::*;

/// Unified Create / Edit page matching iOS Reminders flat layout (08-ui-design §3.3).
#[component]
pub fn ItemFormPage(item: Option<Item>, on_close: Callback<()>) -> impl IntoView {
    let store = expect_context::<AppStore>();
    let items_svc = StoredValue::new(expect_context::<WebServices>().items);

    let is_edit = item.is_some();
    let edit_meta = StoredValue::new(
        item.as_ref()
            .map(|it| (it.id, it.version, it.kind, it.schedule.clone())),
    );
    let init_draft = match &item {
        Some(it) => {
            ItemFormDraft::from_item(it, store.today.get_untracked(), &store.tz.get_untracked())
        }
        None => ItemFormDraft::for_new(
            store.active_view.get_untracked(),
            store.today.get_untracked(),
        ),
    };

    let (draft, set_draft) = signal(init_draft);
    let (submitting, set_submitting) = signal(false);
    let (error, set_error) = signal(Option::<String>::None);

    let title_ref = NodeRef::<leptos::html::Input>::new();
    if !is_edit {
        Effect::new(move |_| {
            if let Some(el) = title_ref.get() {
                let _ = el.focus();
            }
        });
    }

    let can_submit = Memo::new(move |_| !draft.get().title.trim().is_empty() && !submitting.get());

    let handle_submit = move |_| {
        if !can_submit.get_untracked() {
            return;
        }
        let cur = draft.get_untracked();
        let tz = store.tz.get_untracked();
        let svc = items_svc.get_value();

        if let Some((id, ver, orig_kind, orig_schedule)) = edit_meta.get_value() {
            let patch = match cur.to_patch_item(orig_kind, orig_schedule.as_ref(), &tz) {
                Ok(p) => p,
                Err(msg) => return set_error.set(Some(msg)),
            };
            set_error.set(None);
            set_submitting.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                match svc.patch_item(id, patch, ver).await {
                    Ok(_) => {
                        set_submitting.set(false);
                        on_close.run(());
                    }
                    Err(err) => {
                        set_submitting.set(false);
                        set_error.set(Some(err.to_string()));
                    }
                }
            });
        } else {
            let input = match cur.to_new_item(&tz) {
                Ok(i) => i,
                Err(msg) => return set_error.set(Some(msg)),
            };
            set_error.set(None);
            set_submitting.set(true);
            wasm_bindgen_futures::spawn_local(async move {
                match svc.create_item(input).await {
                    Ok(_) => {
                        set_submitting.set(false);
                        on_close.run(());
                    }
                    Err(err) => {
                        set_submitting.set(false);
                        set_error.set(Some(err.to_string()));
                    }
                }
            });
        }
    };

    let handle_delete = move |_| {
        let Some((id, _, _, _)) = edit_meta.get_value() else {
            return;
        };
        let svc = items_svc.get_value();
        wasm_bindgen_futures::spawn_local(async move {
            match svc.delete_item(id).await {
                Ok(()) => on_close.run(()),
                Err(err) => set_error.set(Some(err.to_string())),
            }
        });
    };

    view! {
        <div class="sheet-page" role="dialog" aria-modal="true" aria-label=if is_edit { "编辑事项" } else { "新提醒事项" }>
            <header class="sheet-header">
                <button type="button" class="sheet-text-btn" on:click=move |_| on_close.run(())>"取消"</button>
                <h2 class="sheet-title">{if is_edit { "编辑事项" } else { "新提醒事项" }}</h2>
                <button
                    type="button"
                    class="sheet-text-btn sheet-text-btn-primary"
                    disabled=move || !can_submit.get()
                    on:click=handle_submit
                >
                    {move || match (submitting.get(), is_edit) {
                        (true, true) => "保存中",
                        (true, false) => "添加中",
                        (false, true) => "保存",
                        (false, false) => "添加",
                    }}
                </button>
            </header>

            <div class="sheet-body">
                <section class="form-card">
                    <input
                        node_ref=title_ref
                        class="form-plain-input"
                        type="text"
                        placeholder="标题"
                        autofocus=!is_edit
                        prop:value=move || draft.get().title
                        on:input=move |ev| set_draft.update(|d| d.title = event_target_value(&ev))
                    />
                    <div class="form-divider"></div>
                    <textarea
                        class="form-plain-textarea"
                        rows=3
                        placeholder="备注"
                        prop:value=move || draft.get().notes
                        on:input=move |ev| set_draft.update(|d| d.notes = event_target_value(&ev))
                    ></textarea>
                </section>

                <ScheduleSection
                    draft=draft
                    set_draft=set_draft
                    today=Signal::derive(move || store.today.get())
                />

                <section class="form-card">
                    <div class="form-row">
                        <span class="form-row-label">"优先级"</span>
                        <select
                            class="form-inline-select"
                            prop:value=move || draft.get().priority.0.to_string()
                            on:change=move |ev| {
                                let v: u8 = event_target_value(&ev).parse().unwrap_or(0);
                                set_draft.update(|d| d.priority = Priority(v.min(3)));
                            }
                        >
                            <option value="0">"无"</option>
                            <option value="1">"低"</option>
                            <option value="2">"中"</option>
                            <option value="3">"高"</option>
                        </select>
                    </div>
                    <div class="form-divider"></div>
                    <div class="form-row">
                        <span class="form-row-label">"标签"</span>
                        <input
                            class="form-inline-input"
                            type="text"
                            placeholder="可选，逗号分隔"
                            prop:value=move || draft.get().tags_text
                            on:input=move |ev| set_draft.update(|d| d.tags_text = event_target_value(&ev))
                        />
                    </div>
                </section>

                {is_edit.then(|| view! {
                    <section class="form-card">
                        <button type="button" class="form-danger-btn" on:click=handle_delete>
                            "删除此事项"
                        </button>
                    </section>
                })}

                <Show when=move || error.get().is_some()>
                    <div class="dtd-editor-error" role="alert">
                        {move || error.get().unwrap_or_default()}
                    </div>
                </Show>
            </div>
        </div>
    }
}
