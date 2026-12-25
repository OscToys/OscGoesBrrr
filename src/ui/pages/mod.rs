use super::*;
mod home;
mod logs;
mod navigation;

pub(super) use home::HomeState;
pub(super) use logs::LogState;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Page {
    Home,
    Logs,
    AvatarDebugger,
}

impl Page {
    pub(super) fn id(self) -> &'static str {
        match self {
            Self::Home => "home",
            Self::Logs => "logs",
            Self::AvatarDebugger => "avatarDebugger",
        }
    }

    pub(super) fn snapshot_request(self) -> SnapshotRequest {
        match self {
            Self::Home => SnapshotRequest::Home,
            Self::Logs => SnapshotRequest::Logs,
            Self::AvatarDebugger => SnapshotRequest::Parameters,
        }
    }
}

impl Desktop {
    pub(super) fn render_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        let mut body = stack().p(px(theme::GUTTER));
        if self.page == Page::Home {
            let height = window.viewport_size().height - px(theme::TITLE_BAR_HEIGHT);
            let view = cx.weak_entity();
            body = body
                .when(self.home.overflow, |d| d.pr(px(theme::GUTTER + 10.)))
                .on_children_prepainted(move |children, _, cx| {
                    let bottom = children
                        .last()
                        .zip(children.first())
                        .map_or(px(0.), |(last, first)| {
                            last.bottom() - first.top() + px(theme::GUTTER * 2.)
                        });
                    let _ = view.update(cx, |app, cx| {
                        if app.home.overflow != (bottom > height) {
                            app.home.overflow = bottom > height;
                            cx.notify();
                        }
                    });
                });
        }
        if self.developer_controls() {
            body = self.storage_panels(body, cx);
        }
        if !self.error.is_empty() {
            body = body.child(
                div()
                    .id("app-error")
                    .role(gpui::Role::Alert)
                    .aria_label(self.error.clone())
                    .child(self.error.clone()),
            )
        }
        if self.page == Page::Home && self.snap.update != self.home.dismissed_update {
            self.home.dismissed_update = None;
            if let Some(status) = &self.snap.update {
                body = body.child(self.update_panel(status, cx));
            }
        }
        if !self.developer_controls() {
            body = self.storage_panels(body, cx);
        }
        body = body.child(match self.page {
            Page::AvatarDebugger => self.render_debugger(window, cx),
            Page::Logs => self.render_logs(window, cx),
            Page::Home => self.render_home(&Arc::clone(&self.config.data), window, cx),
        });
        let page = div().flex_1().min_w_0().h_full().relative();
        if self.page == Page::Home {
            page.child(
                div()
                    .size_full()
                    .id("home-content")
                    .overflow_y_scroll()
                    .track_scroll(&self.home.scroll)
                    .child(body),
            )
            .child(Wheel::Scroll(self.home.scroll.clone()).layer("home-wheel", window, cx, |_| {}))
            .vertical_scrollbar(&self.home.scroll)
            .into_any_element()
        } else {
            page.child(body)
                .overflow_y_scrollbar()
                .id(self.page.id())
                .into_any_element()
        }
    }
}
