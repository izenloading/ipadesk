//! The window: choose an app, choose a version, then install.
use crate::{
    state::{Account, Notice, PAGE, Target, Task, Ui},
    text::{self, Lang},
};
use ipa_desk_core::{App, Approval, Change, Device, Package, Release};
use nsh_base::{button, input};
use nsh_core::prelude::*;

const BACK: AdaptiveColor = AdaptiveColor::rgb(0xf4f5f8, 0x17181c);
const CARD: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0x212329);
const FIELD: AdaptiveColor = AdaptiveColor::rgb(0xf7f8fa, 0x191a1f);
const EDGE: AdaptiveColor = AdaptiveColor::rgb(0xdfe2e8, 0x363941);
const INK: AdaptiveColor = AdaptiveColor::rgb(0x1b1e25, 0xeceef2);
const DIM: AdaptiveColor = AdaptiveColor::rgb(0x626977, 0xa0a6b3);
const BLUE: AdaptiveColor = AdaptiveColor::rgb(0x1f5fe0, 0x3d78f0);
const LINK: AdaptiveColor = AdaptiveColor::rgb(0x1f5fe0, 0x86aeff);
const TINT: AdaptiveColor = AdaptiveColor::rgb(0xe7eefd, 0x26334f);
const WHITE: AdaptiveColor = AdaptiveColor::rgb(0xffffff, 0xffffff);
const GREEN: AdaptiveColor = AdaptiveColor::rgb(0x18794e, 0x57c794);
const AMBER: AdaptiveColor = AdaptiveColor::rgb(0x93500a, 0xf0b45f);

fn words(content: impl IntoReactive<SharedString>, size: f32, color: AdaptiveColor) -> Text {
    text(content).text_size(px(size)).text_color(color)
}

/// One line that gives way when there is no room.
fn line(content: impl IntoReactive<SharedString>, size: f32, color: AdaptiveColor) -> Text {
    words(content, size, color).number_of_lines(1)
}

fn row(gap: f32) -> View {
    view().flex_row().items_center().gap(px(gap))
}

fn card() -> View {
    view().bg(CARD).border_1().border_color(EDGE).rounded(px(12.0)).p(px(14.0)).gap(px(10.0)).min_h(px(0.0))
}

#[derive(Clone, Copy, PartialEq)]
enum Look {
    Main,
    Plain,
    Quiet,
}

fn press(
    id: &'static str,
    look: Look,
    label: impl Fn() -> &'static str + Copy + 'static,
    off: impl Fn() -> bool + 'static,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    let (back, ink) = match look {
        Look::Main => (BLUE, WHITE),
        Look::Plain => (TINT, LINK),
        Look::Quiet => (AdaptiveColor::TRANSPARENT, LINK),
    };
    button()
        .test_id(id)
        .disabled(off)
        .on_press(action)
        .px(px(if look == Look::Quiet { 6.0 } else { 13.0 }))
        .py(px(6.0))
        .rounded(px(8.0))
        .flex_shrink_0()
        .bg(back)
        .hover(|s| s.opacity(0.85))
        .active(|s| s.opacity(0.65))
        .disabled_style(|s| s.opacity(0.4))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(LINK).outline_offset(px(1.0)))
        .child(line(label, 13.0, ink).font_weight(FontWeight::MEDIUM))
}

fn field(
    ui: Ui,
    id: &'static str,
    label: impl Fn() -> &'static str + Copy + 'static,
    value: Signal<String>,
    task: Task,
) -> impl IntoElement {
    input()
        .test_id(id)
        .label(label)
        .placeholder(move || label().to_owned())
        .value(move || value.get())
        .on_change(move |s: &str| {
            if value.get_untracked() != s {
                value.set(s.to_owned());
            }
        })
        .on_submit(move |_: &str| ui.start(task))
        .flex_1()
        .min_w(px(0.0))
        .h(px(32.0))
        .px(px(10.0))
        .text_size(px(13.0))
        .text_color(INK)
        .bg(FIELD)
        .border_1()
        .border_color(EDGE)
        .rounded(px(8.0))
}

fn heading(number: &'static str, title: impl Fn() -> &'static str + 'static) -> View {
    row(8.0)
        .h(px(28.0))
        .flex_shrink_0()
        .child(
            view()
                .size(px(20.0))
                .rounded(px(10.0))
                .bg(TINT)
                .items_center()
                .justify_center()
                .child(line(number, 12.0, LINK).font_weight(FontWeight::SEMIBOLD)),
        )
        .child(line(title, 15.0, INK).font_weight(FontWeight::SEMIBOLD))
}

/// A choice in a list: what it is, a second line, and whether it is the one.
fn choice(
    id: String,
    title: String,
    detail: impl IntoReactive<SharedString>,
    chosen: impl Fn() -> bool + Copy + 'static,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    button()
        .test_id(&id)
        .on_press(action)
        .w_full()
        .px(px(10.0))
        .py(px(7.0))
        .gap(px(2.0))
        .rounded(px(8.0))
        .flex_shrink_0()
        .bg(move || if chosen() { TINT } else { AdaptiveColor::TRANSPARENT })
        .hover(|s| s.opacity(0.8))
        .focus_visible(|s| s.outline(px(2.0)).outline_color(LINK).outline_offset(px(-2.0)))
        .child(
            view()
                .w_full()
                .gap(px(2.0))
                .child(line(title, 13.5, INK).font_weight(FontWeight::MEDIUM))
                .child(line(detail, 12.0, DIM)),
        )
}

fn hint(content: impl IntoReactive<SharedString>) -> View {
    view().p(px(10.0)).child(words(content, 13.0, DIM))
}

pub fn window(ui: Ui) -> impl IntoElement {
    view()
        .flex_1()
        .bg(BACK)
        .p_safe_area()
        .on_file_drop(move |event: &FileDropEvent| {
            let ipa = |p: &std::path::PathBuf| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ipa"));
            if let Some(file) = event.uris.iter().filter_map(|uri| crate::state::file_of(uri)).find(ipa) {
                ui.open_file(file);
            }
        })
        .child(
            view()
                .flex_1()
                .min_h(px(0.0))
                .p(px(18.0))
                .gap(px(14.0))
                .child(header(ui))
                .child(
                    view()
                        .flex_row()
                        .flex_1()
                        .min_h(px(0.0))
                        .gap(px(14.0))
                        .child(apps(ui).flex_1().min_w(px(0.0)))
                        .child(versions(ui).flex_1().min_w(px(0.0))),
                )
                .child(install(ui)),
        )
}

fn header(ui: Ui) -> impl IntoElement {
    row(12.0)
        .child(line("IPA Desk", 22.0, INK).font_weight(FontWeight::SEMIBOLD))
        .child(
            line(move || ui.say("安装指定版本的 iPhone 应用", "Install the app version you choose"), 13.0, DIM)
                .flex_1(),
        )
        .child(press(
            "account",
            Look::Quiet,
            move || ui.say("检查登录", "Check Sign-In"),
            move || ui.busy(),
            move || ui.start(Task::Account),
        ))
        .child(when(
            move || ui.account.with(|a| matches!(a, Account::In(_))),
            move || {
                line(
                    move || match ui.account.get() {
                        Account::In(name) => {
                            ui.lang.get().pick(format!("已登录：{name}"), format!("Signed in: {name}"))
                        }
                        Account::Unknown => String::new(),
                    },
                    12.0,
                    GREEN,
                )
                .max_w(px(220.0))
            },
        ))
        .child(press(
            "language",
            Look::Plain,
            // The name of the language it changes to, in that language.
            move || ui.say("English", "中文"),
            || false,
            move || ui.set_language(ui.lang.get_untracked().pick(Lang::English, Lang::Chinese)),
        ))
}

fn apps(ui: Ui) -> View {
    let label = move || ui.say("应用名称、App Store 链接或 ID", "App name, App Store link or ID");
    card()
        .child(
            row(8.0)
                .child(heading("1", move || ui.say("选择应用", "Choose an App")).flex_1())
                .child(press(
                    "import",
                    Look::Quiet,
                    move || ui.say("使用已有 IPA…", "Use an IPA File…"),
                    move || ui.busy(),
                    move || ui.start(Task::Import),
                )),
        )
        .child(row(8.0).child(field(ui, "query", label, ui.query, Task::Search)).child(press(
            "search",
            Look::Main,
            move || ui.say("搜索", "Search"),
            move || ui.busy() || ui.query.with(|q| q.trim().is_empty()),
            move || ui.start(Task::Search),
        )))
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .gap(px(2.0))
                    .child(when(
                        move || ui.results.with(Vec::is_empty),
                        move || {
                            hint(move || {
                                ui.say(
                                    "搜索你的 Apple 账号获取过的应用。也可以把 IPA 文件拖进窗口。",
                                    "Search for an app your Apple Account already has. You can also drop an IPA file here.",
                                )
                            })
                        },
                    ))
                    .child(each(move || ui.results.get(), |a: &App| a.id, move |app, _| result(ui, app.get_untracked()))),
            ),
        )
}

fn result(ui: Ui, app: App) -> impl IntoElement {
    let id = app.id;
    let latest = app.latest.clone();
    let detail = move || {
        if latest.is_empty() {
            return ui
                .say(
                    "商店已没有该应用的页面，仍可尝试查询版本",
                    "No store page any more; versions may still be available",
                )
                .to_owned();
        }
        ui.lang.get().pick(format!("最新版 {latest}  ·  ID {id}"), format!("Latest {latest}  ·  ID {id}"))
    };
    let picked = app.clone();
    choice(
        format!("app-{id}"),
        app.name,
        detail,
        move || ui.app.with(|a| a.as_ref().is_some_and(|a| a.id == id)),
        move || ui.choose_app(picked.clone()),
    )
}

fn versions(ui: Ui) -> View {
    let label =
        move || ui.say("版本号，例如 12.31.1，或外部版本 ID", "Version such as 12.31.1, or external version ID");
    let has_app = move || ui.app.with(Option::is_some);
    let shown = computed(move || match ui.found.get() {
        Some((_, found)) => found.matches,
        None => ui.releases.get(),
    });
    card()
        .child(heading("2", move || ui.say("选择版本", "Choose a Version")))
        .child(row(8.0).child(field(ui, "wanted", label, ui.wanted, Task::Find)).child(press(
            "find",
            Look::Main,
            move || ui.say("查找版本", "Find"),
            move || ui.busy() || !has_app() || ui.wanted.with(|w| w.trim().is_empty()),
            move || ui.start(Task::Find),
        )))
        .child(
            scroll().flex_1().min_h(px(0.0)).child(
                view()
                    .gap(px(2.0))
                    .child(when(
                        move || !has_app(),
                        move || hint(move || ui.say("先在左侧选择一个应用。", "Choose an app on the left first.")),
                    ))
                    .child(when(
                        move || ui.found.with(|f| f.as_ref().is_some_and(|(_, f)| f.matches.is_empty())),
                        move || hint(move || missing(ui)),
                    ))
                    .child(each(
                        move || shown.get(),
                        |r: &Release| r.external,
                        move |release, _| version(ui, release.get_untracked()),
                    )),
            ),
        )
        .child(when(move || ui.ids.with(|ids| !ids.is_empty()), move || footer(ui)))
}

fn missing(ui: Ui) -> String {
    let Some((wanted, found)) = ui.found.get() else { return String::new() };
    let l = ui.lang.get();
    if found.complete {
        l.pick(format!("已查完全部版本，没有 {wanted}。"), format!("Every version was checked. There is no {wanted}."))
    } else {
        l.pick(
            format!("在最可能的位置没有找到 {wanted}。还有版本没有查，点「查完全部」可以确认。"),
            format!("{wanted} is not where it was expected. Some versions are unchecked; choose Check All to be sure."),
        )
    }
}

fn version(ui: Ui, release: Release) -> impl IntoElement {
    let external = release.external;
    let detail =
        if release.date.is_empty() { format!("ID {external}") } else { format!("{}  ·  ID {external}", release.date) };
    let title = release.version.clone();
    choice(
        format!("release-{external}"),
        title,
        detail,
        move || ui.target.with(|t| matches!(t, Some(Target::Release(_, r)) if r.external == external)),
        move || ui.choose_release(release.clone()),
    )
}

fn footer(ui: Ui) -> impl IntoElement {
    let unread = move || ui.unread.get() > 0;
    row(4.0)
        .child(
            line(
                move || {
                    let all = ui.ids.with(Vec::len);
                    let done = all - ui.unread.get().min(all);
                    ui.lang.get().pick(format!("已查 {done} / {all} 个版本"), format!("{done} of {all} checked"))
                },
                12.0,
                DIM,
            )
            .flex_1(),
        )
        .child(when(
            move || ui.found.with(Option::is_some),
            move || {
                press("show-all", Look::Quiet, move || ui.say("返回列表", "Show List"), || false, move || ui.show_all())
            },
        ))
        .child(when(unread, move || {
            press(
                "more",
                Look::Quiet,
                move || ui.say("再查 10 个", "Check 10 More"),
                move || ui.busy(),
                move || ui.start(Task::More),
            )
        }))
        .child(when(unread, move || {
            press(
                "rest",
                Look::Quiet,
                move || ui.say("查完全部", "Check All"),
                move || ui.busy(),
                move || ui.start(Task::Rest),
            )
        }))
}

fn install(ui: Ui) -> impl IntoElement {
    let ready = move || ui.target.with(Option::is_some);
    let release = move || ui.target.with(|t| matches!(t, Some(Target::Release(..))));
    card()
        .flex_shrink_0()
        .child(
            row(8.0)
                .child(heading("3", move || ui.say("安装到 iPhone", "Install on iPhone")).flex_1())
                .child(when(
                    move || ui.device.with(Option::is_none) && ui.devices.with(Vec::is_empty),
                    move || line(move || ui.say("尚未检测设备", "Device not checked"), 12.0, DIM),
                ))
                .child(each(
                    move || ui.devices.get(),
                    |d: &Device| d.udid.clone(),
                    move |d, _| device(ui, d.get_untracked()),
                ))
                .child(press(
                    "devices",
                    Look::Quiet,
                    move || ui.say("检测设备", "Find Devices"),
                    move || ui.busy(),
                    move || ui.start(Task::Devices),
                )),
        )
        .child(
            row(10.0)
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .gap(px(3.0))
                        .child(line(move || target(ui), 13.5, INK).font_weight(FontWeight::MEDIUM))
                        .child(row(2.0).child(line(move || folder(ui), 12.0, DIM)).child(press(
                            "folder",
                            Look::Quiet,
                            move || ui.say("更改…", "Change…"),
                            move || ui.busy(),
                            move || ui.choose_folder(),
                        ))),
                )
                .child(press(
                    "download",
                    Look::Plain,
                    move || ui.say("仅下载", "Download Only"),
                    move || ui.busy() || !release(),
                    move || ui.start(Task::Download),
                ))
                .child(press(
                    "prepare",
                    Look::Main,
                    move || {
                        if release() {
                            ui.say("下载并安装", "Download & Install")
                        } else {
                            ui.say("安装", "Install")
                        }
                    },
                    move || ui.busy() || !ready() || ui.approval.with(Option::is_some),
                    move || ui.start(Task::Prepare),
                )),
        )
        .child(when(move || ui.busy(), move || progress(ui)))
        .child(dynamic(move || ui.approval.get().map(|approval| confirm(ui, approval).into_element())))
        .child(dynamic(move || ui.notice.get().map(|shown| notice(ui, shown).into_element())))
}

fn target(ui: Ui) -> String {
    match ui.target.get() {
        None => ui.say("还没有选择版本", "No version chosen").to_owned(),
        Some(Target::Release(app, release)) => format!("{}  {}", app.name, release.version),
        Some(Target::File(file, package)) => {
            let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            format!("{}  ·  {name}", named(&package))
        }
    }
}

fn named(package: &Package) -> String {
    format!("{}  {} ({})", package.name, package.version, package.build)
}

fn folder(ui: Ui) -> String {
    let folder = ui.folder.get().to_string_lossy().into_owned();
    let home = std::env::var("HOME").unwrap_or_default();
    let short = match folder.strip_prefix(&home) {
        Some(rest) if !home.is_empty() && rest.starts_with('/') => format!("~{rest}"),
        _ => folder,
    };
    ui.lang.get().pick(format!("保存到 {short}"), format!("Save to {short}"))
}

fn device(ui: Ui, device: Device) -> impl IntoElement {
    let udid = device.udid.clone();
    let title = format!("{}  ·  iOS {}  ·  …{}", device.name, device.os, device.tail());
    let chosen = computed(move || ui.device.with(|d| d.as_ref().is_some_and(|d| d.udid == udid)));
    button()
        .test_id(&format!("device-{}", device.tail()))
        .on_press(move || ui.choose_device(device.clone()))
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(move || if chosen.get() { BLUE } else { EDGE })
        .bg(move || if chosen.get() { TINT } else { CARD })
        .focus_visible(|s| s.outline(px(2.0)).outline_color(LINK))
        .child(line(title, 12.0, INK).max_w(px(260.0)))
}

fn panel(color: AdaptiveColor) -> View {
    view().p(px(12.0)).gap(px(8.0)).rounded(px(10.0)).bg(FIELD).border_1().border_color(color)
}

fn progress(ui: Ui) -> impl IntoElement {
    let fixed = move || ui.task.get() == Some(Task::Install);
    panel(EDGE).test_id("progress").child(
        row(10.0)
            .child(words(move || text::stage(ui.stage.get(), ui.lang.get()), 13.0, INK).flex_1())
            .child(line(move || text::elapsed(ui.seconds.get()), 12.0, DIM))
            .child(when(
                move || !fixed(),
                move || press("stop", Look::Quiet, move || ui.say("停止", "Stop"), || false, move || ui.stop()),
            )),
    )
}

fn confirm(ui: Ui, approval: Approval) -> impl IntoElement {
    let l = ui.lang.get();
    let change = approval.change();
    let device = format!("{}  ·  {}  ·  iOS {}", approval.device.name, approval.device.model, approval.device.os);
    let package = named(&approval.package);
    let from = match &approval.installed {
        Some((version, build)) => {
            l.pick(format!("手机上现在是 {version} ({build})"), format!("Installed now: {version} ({build})"))
        }
        None => l.pick("手机上没有这个应用", "The app is not on the device").into(),
    };
    let warning = match change {
        Change::Fresh => l.pick("确认后开始安装。", "Installation starts when you confirm."),
        Change::Upgrade => l.pick("会覆盖当前版本，建议先备份应用内的重要数据。", "This replaces the current version. Back up anything important in the app first."),
        Change::Downgrade | Change::Replace => l.pick(
            "旧版本可能读不了新版本的数据，也可能无法登录。请先备份应用内的重要数据。",
            "An older version may not read newer data or may fail to sign in. Back up anything important in the app first.",
        ),
    };
    let unlicensed = !approval.package.licensed;
    panel(BLUE)
        .test_id("confirm")
        .child(line(format!("{}：{package}", text::change(change, l)).replace('：', l.pick("：", ": ")), 14.0, INK).font_weight(FontWeight::SEMIBOLD))
        .child(line(device, 12.5, DIM))
        .child(line(from, 12.5, DIM))
        .child(words(warning, 12.5, if change == Change::Fresh { DIM } else { AMBER }))
        .child(unlicensed.then(|| {
            words(
                l.pick(
                    "这个 IPA 不含 App Store 授权数据。如果没有适用于这台设备的签名，手机会拒绝安装。",
                    "This IPA has no App Store license data. Unless it is signed for this device, the iPhone will refuse it.",
                ),
                12.5,
                AMBER,
            )
        }))
        .child(
            row(8.0)
                .justify_end()
                .child(press(
                    "cancel",
                    Look::Quiet,
                    move || ui.say("取消", "Cancel"),
                    || false,
                    move || ui.approval.set(None),
                ))
                .child(press(
                    "confirm-install",
                    Look::Main,
                    move || ui.say("确认安装", "Install Now"),
                    move || ui.busy(),
                    move || ui.start(Task::Install),
                )),
        )
}

fn notice(ui: Ui, notice: Notice) -> impl IntoElement {
    let l = ui.lang.get();
    let mut actions: Vec<AnyElement> = Vec::new();
    let mut fix = |fix: text::Fix| {
        let id = match fix {
            text::Fix::SignIn => "fix-sign-in",
            text::Fix::StorePage => "fix-store",
            text::Fix::ShowFile => "fix-file",
            text::Fix::Configurator => "fix-configurator",
            text::Fix::ChooseFolder => "fix-folder",
        };
        press(id, Look::Plain, move || fix.label(ui.lang.get()), || false, move || ui.fix(fix)).into_element()
    };
    let (color, title, body) = match notice {
        Notice::Problem(failure, task) => {
            let advice = text::advice(&failure, l);
            actions.extend(advice.fixes.into_iter().map(&mut fix));
            if advice.retry {
                actions.push(
                    press(
                        "retry",
                        Look::Main,
                        move || ui.say("重新检查", "Check Again"),
                        move || ui.busy(),
                        move || ui.start(task),
                    )
                    .into_element(),
                );
            }
            (AMBER, advice.title, advice.body)
        }
        Notice::Downloaded(file, package) => {
            actions.push(fix(text::Fix::ShowFile));
            let name = file.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            (GREEN, l.pick("下载完成，内容已核对", "Downloaded and checked").to_owned(), format!("{}  ·  {name}", named(&package)))
        }
        Notice::Installed(name, version) => (
            GREEN,
            l.pick(format!("{name} {version} 已安装"), format!("{name} {version} is installed")),
            l.pick(
                "已在手机上核对版本。请打开应用确认能正常使用，并在 App Store 设置中关闭自动更新，以免被升级。",
                "The version on the device was confirmed. Open the app to make sure it works, and turn off automatic updates in App Store settings to keep this version.",
            )
            .to_owned(),
        ),
        Notice::Wait => (
            AMBER,
            l.pick("正在安装，暂时不能退出", "Installing; cannot quit yet").to_owned(),
            l.pick("请等手机安装完成后再关闭窗口。", "Close the window when the installation is done.").to_owned(),
        ),
    };
    panel(color)
        .test_id("notice")
        .role(AccessibilityRole::Alert)
        .child(line(title, 14.0, color).font_weight(FontWeight::SEMIBOLD))
        .child(words(body, 13.0, INK).selectable(true))
        .child(
            row(8.0)
                .justify_end()
                .child(press(
                    "dismiss",
                    Look::Quiet,
                    move || ui.say("关闭提示", "Dismiss"),
                    || false,
                    move || ui.notice.set(None),
                ))
                .children(actions),
        )
}

// The button says how many.
const _: () = assert!(PAGE == 10);
