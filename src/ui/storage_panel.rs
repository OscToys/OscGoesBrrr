use super::*;

impl Desktop {
    pub(super) fn storage_panels(&self, mut body: Div, cx: &mut Context<Self>) -> Div {
        for (kind, doc) in [
            (DocumentKind::Config, &self.config),
            (DocumentKind::History, &self.history),
        ] {
            if self.open.contains("dev") || doc.error.is_some() {
                body = body.child(self.storage_panel(kind, doc, cx));
            }
        }
        body
    }

    fn storage_panel(&self, kind: DocumentKind, d: &Document, cx: &mut Context<Self>) -> Div {
        let history = kind == DocumentKind::History;
        let file = kind.filename();
        let mut section = column();
        if let Some(e) = &d.error {
            let key = if d.invalid {
                "loadFailed"
            } else {
                "unsavedChanges"
            };
            section = section.child(
                div()
                    .text_color(cx.theme().danger)
                    .child(format!("{}  {file}  {e}", self.t(key))),
            );
        }
        let mut actions = row().child(self.button(
            format!("open-{file}"),
            self.t("openFile").replace("{{file}}", file),
            false,
            cx,
            move |app, _| {
                let doc = app.document_mut(kind);
                doc.flush();
                if let Err(e) = open::that(&doc.path) {
                    app.error = e.to_string()
                }
            },
        ));
        for op in ["reload", "reset", "retry"] {
            if op == "retry" && (d.invalid || d.error.is_none()) {
                continue;
            }
            let key = match op {
                "reload" if history => "reloadHistory",
                "reload" => "reloadConfig",
                "reset" => "resetFile",
                _ => "retry",
            };
            let msg = match op {
                "reset" => self.t("overwrite").replace("{{file}}", file).replace(
                    "{{label}}",
                    &self.t(if history { "backend" } else { "settings" }),
                ),
                _ => self.t(if history {
                    "confirmReloadHistory"
                } else {
                    "confirmReload"
                }),
            };
            let label = self.t(key).replace("{{file}}", file);
            actions = actions.child(
                button(format!("{op}-{file}"), label.clone(), false).on_click(cx.listener(
                    move |app, _, window, cx| {
                        if op == "retry" {
                            app.storage_action(kind, op);
                            cx.notify();
                        } else {
                            app.confirm(&label, &msg, &label, window, cx, move |app, _, _| {
                                app.storage_action(kind, op);
                            });
                        }
                    },
                )),
            );
        }
        section.child(actions)
    }

    fn document_mut(&mut self, kind: DocumentKind) -> &mut Document {
        match kind {
            DocumentKind::Config => &mut self.config,
            DocumentKind::History => &mut self.history,
        }
    }

    fn storage_action(&mut self, kind: DocumentKind, op: &str) {
        let doc = self.document_mut(kind);
        match op {
            "reload" => doc.reload(),
            "reset" => doc.reset(),
            _ => {
                doc.flush();
            }
        }
        if kind == DocumentKind::Config {
            self.clear_fields();
            self.publish();
        }
    }
}
