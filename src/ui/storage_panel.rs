use super::*;

impl Desktop {
    pub(super) fn draft_conflict(&self, draft: &str, cx: &mut Context<Self>) -> Div {
        let value = draft.to_owned();
        alert_content(
            "draft-conflict",
            format!("{}\n{draft}", self.t("draftConflict")),
            stack()
                .gap(px(4.))
                .child(self.t("draftConflict"))
                .child(div().truncate().child(value.clone())),
            false,
        )
        .child(
            button("copy-draft".into(), self.t("copyDraft"), true)
                .debug_selector(|| "copy-draft".into())
                .on_click(move |_, _, cx| {
                    cx.write_to_clipboard(gpui::ClipboardItem::new_string(value.clone()));
                }),
        )
        .child(
            button("discard-draft".into(), self.t("discardDraft"), false)
                .debug_selector(|| "discard-draft".into())
                .on_click(cx.listener(|app, _, _, cx| {
                    app.recovered_drafts.pop();
                    cx.notify();
                })),
        )
    }

    pub(super) fn file_error(&self, kind: DocumentKind, doc: &Document) -> String {
        let file = kind.filename();
        if doc.conflicted() {
            self.t("fileChanged").replace("{{file}}", file)
        } else {
            format!("{file}  {}", doc.error.as_deref().unwrap_or_default())
        }
    }

    pub(super) fn storage_panels(&self, mut body: Div, cx: &mut Context<Self>) -> Div {
        for (kind, doc) in [
            (DocumentKind::Config, &self.config),
            (DocumentKind::History, &self.history),
        ] {
            if doc.migrating() && doc.error.is_none() {
                body = body.child(self.t("migratingSettings"));
            } else if self.developer_controls() || doc.error.is_some() {
                body = body.child(self.storage_panel(kind, doc, cx));
            }
        }
        body
    }

    fn storage_panel(&self, kind: DocumentKind, d: &Document, cx: &mut Context<Self>) -> Div {
        let history = kind == DocumentKind::History;
        let file = kind.filename();
        let mut section = column();
        if d.error.is_some() {
            let key = if d.invalid {
                "loadFailed"
            } else if d.migrating() {
                "migrationFailed"
            } else if !d.has_pending_changes() {
                "resetFailed"
            } else {
                "unsavedChanges"
            };
            let mut message = format!("{}  {}", self.t(key), self.file_error(kind, d));
            if d.invalid && !history {
                message.push_str(&format!("\n{}", self.t("outputsPaused")));
            }
            if d.invalid && d.has_pending_changes() {
                message.push_str(&format!("\n{}", self.t("pendingReload")));
            }
            section = section.child(
                div()
                    .id(SharedString::from(format!("error-{file}")))
                    .role(gpui::Role::Alert)
                    .aria_label(message.clone())
                    .text_color(cx.theme().danger)
                    .child(message),
            );
        }
        let mut actions = row().child(self.button(
            format!("open-{file}"),
            self.t("openFile").replace("{{file}}", file),
            false,
            cx,
            move |app, cx| app.queue_file(kind, Operation::SaveAndOpen, cx),
        ));
        for (action, id, key) in [
            (
                Operation::Reload,
                "reload",
                if history {
                    "reloadHistory"
                } else {
                    "reloadConfig"
                },
            ),
            (Operation::Reset, "reset", "resetFile"),
        ] {
            let msg = if action == Operation::Reset {
                self.t("overwrite").replace("{{file}}", file).replace(
                    "{{label}}",
                    &self.t(if history { "backend" } else { "settings" }),
                )
            } else {
                self.t(if history {
                    "confirmReloadHistory"
                } else {
                    "confirmReload"
                })
            };
            let label = self.t(key).replace("{{file}}", file);
            actions = actions.child(
                button(format!("{id}-{file}"), label.clone(), false)
                    .debug_selector(move || format!("{id}-{file}"))
                    .on_click(cx.listener(move |app, _, window, cx| {
                        let shown = app.document(kind).revision();
                        app.confirm(&label, &msg, &label, window, cx, move |app, _, cx| {
                            app.queue_file_at(kind, action, shown, cx);
                        });
                    })),
            );
        }
        if d.has_pending_changes() && d.error.is_some() {
            actions = actions.child(self.button(
                format!("retry-{file}"),
                self.t("retry"),
                false,
                cx,
                move |app, cx| app.queue_file(kind, Operation::Save, cx),
            ));
        }
        section.child(actions)
    }
}
