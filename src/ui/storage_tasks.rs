//! One ordered stream of disk operations per document. Rendering and device
//! workers continue to use the last accepted snapshot while a job runs.
use super::*;
use crate::storage::{DocumentJob, Revision};

impl Desktop {
    pub(super) fn document(&mut self, kind: DocumentKind) -> &mut Document {
        match kind {
            DocumentKind::Config => &mut self.config,
            DocumentKind::History => &mut self.history,
        }
    }

    pub(super) fn poll_storage(&mut self, disk: bool, cx: &mut Context<Self>) {
        let now = Instant::now();
        for kind in [DocumentKind::Config, DocumentKind::History] {
            if self.file_tasks.get(&kind).is_some_and(|t| !t.is_ready()) {
                continue;
            }
            if let Some(action) = self.document(kind).due(now, disk) {
                self.queue_file(kind, action, cx);
            }
        }
    }

    pub(super) fn queue_file(
        &mut self,
        kind: DocumentKind,
        action: Operation,
        cx: &mut Context<Self>,
    ) {
        let shown = self.document(kind).revision();
        self.queue_file_at(kind, action, shown, cx);
    }

    pub(super) fn queue_file_at(
        &mut self,
        kind: DocumentKind,
        action: Operation,
        shown: Revision,
        cx: &mut Context<Self>,
    ) {
        if self.closing {
            return;
        }
        let previous = self.file_tasks.remove(&kind);
        let task = cx.spawn(async move |weak, cx| {
            if let Some(previous) = previous {
                previous.await;
            }
            let Ok(Some(mut job)) = weak.update(cx, |app, cx| {
                let doc = app.document(kind);
                // A destructive confirmation applies only to the version displayed.
                if matches!(action, Operation::Reload | Operation::Reset)
                    && !doc.matches_revision(&shown)
                {
                    app.error = app.t("settingsChanged");
                    cx.notify();
                    return None;
                }
                if action == Operation::Save && !doc.has_pending_changes() {
                    return None;
                }
                if action == Operation::Reset {
                    cx.notify();
                }
                Some(doc.begin(action))
            }) else {
                return;
            };
            let (job, open_error) = cx
                .background_executor()
                .spawn(async move {
                    job.perform();
                    let error = if action == Operation::SaveAndOpen {
                        open::that_detached(job.path()).err()
                    } else {
                        None
                    };
                    (job, error)
                })
                .await;
            let _ = weak.update(cx, |app, cx| {
                let notify = app.complete_file(kind, action, job, cx);
                if let Some(error) = open_error {
                    app.error = error.to_string();
                }
                if notify {
                    cx.notify();
                }
            });
        });
        self.file_tasks.insert(kind, task);
    }

    fn complete_file(
        &mut self,
        kind: DocumentKind,
        action: Operation,
        job: DocumentJob,
        cx: &mut Context<Self>,
    ) -> bool {
        if kind == DocumentKind::History {
            let notify = self.history.complete(job);
            if action == Operation::Reset {
                self.sync_runtime(cx);
            }
            return notify;
        }
        let generation = self.config.generation;
        let before = self.config.data.clone();
        let was_ready = self.config.ready();
        let notify = self.config.complete(job);
        let replaced = self.config.generation != generation;
        if replaced || was_ready != self.config.ready() {
            if action == Operation::Check {
                self.reconcile_fields(&before, cx);
            } else if replaced {
                // An explicit reload or reset already confirmed discarding edits.
                self.clear_fields();
            }
            self.publish();
        }
        notify
    }

    pub(super) fn save_before_close(&mut self, cx: &mut Context<Self>) -> gpui::Task<bool> {
        if self.closing || self.confirming {
            return gpui::Task::ready(false);
        }
        self.commit_focused(cx);
        self.sync_runtime(cx);
        for kind in [DocumentKind::Config, DocumentKind::History] {
            self.queue_file(kind, Operation::Save, cx);
        }
        self.closing = true;
        let pending = std::mem::take(&mut self.file_tasks);
        cx.spawn(async move |weak, cx| {
            for task in pending.into_values() {
                task.await;
            }
            weak.update(cx, |app, cx| {
                // A slow disk can leave time for another draft. Never close
                // over text that was entered after the snapshot was taken.
                app.commit_focused(cx);
                app.closing = false;
                cx.notify();
                app.recovered_drafts.is_empty()
                    && !app.config.has_pending_changes()
                    && !app.history.has_pending_changes()
            })
            .unwrap_or(false)
        })
    }
}
