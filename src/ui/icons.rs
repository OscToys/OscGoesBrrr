use super::*;
pub(super) fn banner() -> gpui::Img {
    vector(
        "banner",
        include_bytes!("../../assets/icons/ogb-banner.svg"),
        229.,
        theme::TITLE_BAR_HEIGHT,
    )
}

pub(crate) fn icon(name: &'static str, h: f32) -> Div {
    macro_rules! svg {
        ($name:literal) => {
            include_bytes!(concat!("../../assets/icons/", $name, ".svg")).as_slice()
        };
    }
    let bytes = match name {
        "home" => svg!("faHouse"),
        "logs" => svg!("faTerminal"),
        "avatarDebugger" => svg!("faBarsStaggered"),
        "discord" => svg!("faDiscord"),
        "group" => svg!("faCircleNodes"),
        "directions" => svg!("faArrowsLeftRight"),
        "language" => svg!("muiPublic"),
        "remove" => svg!("muiDelete"),
        "add" => svg!("muiAdd"),
        "minus" => svg!("muiRemove"),
        "label" => svg!("muiLabel"),
        "warning" => svg!("muiReportProblemOutlined"),
        "error" => svg!("muiErrorOutlineOutlined"),
        "search" => svg!("muiSearch"),
        "level" => svg!("muiWaves"),
        "play" => svg!("muiPlayArrow"),
        "pause" => svg!("muiPause"),
        "dropdown" => svg!("muiArrowDropDown"),
        "up" => svg!("muiArrowDropUp"),
        "down" => svg!("muiLanguageArrow"),
        _ => unreachable!("unknown icon: {name}"),
    };
    let width = match name {
        "discord" | "directions" => h * 576. / 512.,
        _ => h,
    }
    .round();
    div()
        .flex_none()
        .w(px(width))
        .h(px(h))
        .child(vector(name, bytes, width, h))
}
