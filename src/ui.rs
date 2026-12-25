use std::collections::HashSet;
use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use gpui::{
    div, img, list, px, AnyElement, ClipboardItem, Context, ExternalPaths, FontWeight,
    InteractiveElement, IntoElement, ListAlignment, ListState, MouseButton, ParentElement, Render,
    RenderImage, SharedString, StatefulInteractiveElement, Styled, Window,
};

use crate::checker::runner::StatsSnapshot;
use crate::checker::{self, ResultKind, ResultStore, Results, RunHandle};
use crate::config::Config;
use crate::log::{Entry, Level, Logger};
use crate::runtime;
use crate::theme;

#[derive(Clone, Copy, PartialEq, Eq)]
enum View {
    Table,
    Log,
}

const MONO: &str = "Menlo";
const ROW_OVERDRAW: f32 = 512.;
const POLL_INTERVAL: Duration = Duration::from_millis(100);

pub struct Root {
    config: Config,
    log: Logger,
    handle: Option<RunHandle>,
    logo: Arc<RenderImage>,
    status: String,
    stats: StatsSnapshot,
    tokens: Vec<String>,
    proxies: Vec<String>,
    rows: ListState,
    shown: Range<usize>,
    results: ResultStore,
    table_rows: ListState,
    table_shown: usize,
    last_rev: usize,
    view: View,
}

#[derive(Clone, Copy)]
enum OutputKind {
    Worked,
    Matched,
    Locked,
    Invalid,
}

#[derive(Clone, Copy)]
enum Filter {
    NitroTrial,
    Nitro,
    Bio,
    Avatar,
    Phone,
    Badges,
    PaymentSource,
    Connections,
    Mfa,
    EmailVerified,
    Username,
}

impl Root {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let log = Logger::new();
        log.info("DTC.rs ready");
        log.info("load tokens + proxies, then press CHECK — networking is gated behind it");

        cx.spawn(async move |this, cx| loop {
            cx.background_executor().timer(POLL_INTERVAL).await;
            if this.update(cx, |this, cx| this.poll(cx)).is_err() {
                break;
            }
        })
        .detach();

        Self {
            config: Config::load(),
            log,
            handle: None,
            logo: crate::assets::logo(),
            status: String::new(),
            stats: StatsSnapshot::default(),
            tokens: Vec::new(),
            proxies: Vec::new(),
            rows: ListState::new(0, ListAlignment::Bottom, px(ROW_OVERDRAW)),
            shown: 0..0,
            results: Arc::new(Results::new()),
            table_rows: ListState::new(0, ListAlignment::Bottom, px(ROW_OVERDRAW)),
            table_shown: 0,
            last_rev: 0,
            view: View::Table,
        }
    }

    fn running(&self) -> bool {
        self.handle.is_some()
    }

    fn poll(&mut self, cx: &mut Context<Self>) {
        let rows_changed = sync_rows(&self.rows, &mut self.shown, self.log.retained());
        let total = self.results.len();
        sync_table(&self.table_rows, &mut self.table_shown, total);
        let rev = self.results.rev();
        let rev_changed = rev != self.last_rev;
        self.last_rev = rev;
        let (status, stats) = match self.handle.as_ref() {
            Some(h) => (h.status(), h.stats.snapshot()),
            None => (String::new(), self.stats),
        };
        if rows_changed || rev_changed || status != self.status || stats != self.stats {
            self.status = status;
            self.stats = stats;
            cx.notify();
        }
    }

    fn toggle_run(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.handle.take() {
            handle.cancel();
            self.log.warn("stop requested");
        } else {
            if self.tokens.is_empty() {
                self.log.error("no tokens loaded — paste from clipboard or drop a file first");
                cx.notify();
                return;
            }
            let handle = RunHandle::new();
            self.handle = Some(handle.clone());
            self.stats = StatsSnapshot::default();
            self.results.clear();
            self.table_rows.splice(0..self.table_shown, 0);
            self.table_shown = 0;
            self.log.success(format!("starting check of {} token(s)", self.tokens.len()));
            let cfg = self.config.clone();
            let log = self.log.clone();
            let tokens = self.tokens.clone();
            let proxies = self.proxies.clone();
            let results = self.results.clone();
            runtime::spawn(async move {
                checker::runner::run(cfg, tokens, proxies, log, handle, results).await
            });
        }
        cx.notify();
    }

    fn load_tokens_text(&mut self, text: &str, src: &str, cx: &mut Context<Self>) {
        let added = parse_lines(text);
        let n = added.len();
        self.tokens = added;
        self.log.info(format!("loaded {n} token(s) from {src}"));
        cx.notify();
    }

    fn append_tokens_text(&mut self, text: &str, src: &str, cx: &mut Context<Self>) {
        let before = self.tokens.len();
        merge_lines(&mut self.tokens, text);
        self.log.info(format!(
            "added {} token(s) from {src} ({} total)",
            self.tokens.len() - before,
            self.tokens.len()
        ));
        cx.notify();
    }

    fn load_proxies_text(&mut self, text: &str, src: &str, cx: &mut Context<Self>) {
        let added = parse_lines(text);
        let n = added.len();
        self.proxies = added;
        self.log.info(format!("loaded {n} proxy(ies) from {src}"));
        cx.notify();
    }

    fn append_proxies_text(&mut self, text: &str, src: &str, cx: &mut Context<Self>) {
        let before = self.proxies.len();
        for p in parse_lines(text) {
            if !self.proxies.contains(&p) {
                self.proxies.push(p);
            }
        }
        self.log.info(format!(
            "added {} proxy(ies) from {src} ({} total)",
            self.proxies.len() - before,
            self.proxies.len()
        ));
        cx.notify();
    }

    fn tokens_from_clipboard(&mut self, cx: &mut Context<Self>) {
        match clipboard_text(cx) {
            Some(t) => self.load_tokens_text(&t, "clipboard", cx),
            None => {
                self.log.warn("clipboard is empty");
                cx.notify();
            }
        }
    }

    fn proxies_from_clipboard(&mut self, cx: &mut Context<Self>) {
        match clipboard_text(cx) {
            Some(t) => self.load_proxies_text(&t, "clipboard", cx),
            None => {
                self.log.warn("clipboard is empty");
                cx.notify();
            }
        }
    }

    fn drop_tokens(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        for path in paths.paths() {
            match std::fs::read_to_string(path) {
                Ok(text) => {
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
                    self.append_tokens_text(&text, name, cx);
                }
                Err(e) => {
                    self.log.error(format!("read failed: {e}"));
                    cx.notify();
                }
            }
        }
    }

    fn drop_proxies(&mut self, paths: &ExternalPaths, cx: &mut Context<Self>) {
        for path in paths.paths() {
            match std::fs::read_to_string(path) {
                Ok(text) => {
                    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("file");
                    self.append_proxies_text(&text, name, cx);
                }
                Err(e) => {
                    self.log.error(format!("read failed: {e}"));
                    cx.notify();
                }
            }
        }
    }

    fn clear_tokens(&mut self, cx: &mut Context<Self>) {
        self.tokens.clear();
        self.log.info("cleared tokens");
        cx.notify();
    }

    fn clear_proxies(&mut self, cx: &mut Context<Self>) {
        self.proxies.clear();
        self.log.info("cleared proxies");
        cx.notify();
    }

    fn bump_threads(&mut self, delta: i64, cx: &mut Context<Self>) {
        self.config.threads = (self.config.threads as i64 + delta).max(1) as usize;
        let _ = self.config.save();
        cx.notify();
    }

    fn toggle_proxyless(&mut self, cx: &mut Context<Self>) {
        self.config.proxyless = !self.config.proxyless;
        let _ = self.config.save();
        cx.notify();
    }

    fn toggle_filters_enabled(&mut self, cx: &mut Context<Self>) {
        self.config.filters.enabled = !self.config.filters.enabled;
        let _ = self.config.save();
        cx.notify();
    }

    fn set_match_mode(&mut self, mode: &str, cx: &mut Context<Self>) {
        self.config.filters.match_mode = mode.to_string();
        let _ = self.config.save();
        cx.notify();
    }

    fn output_enabled(&self, k: OutputKind) -> bool {
        let o = &self.config.outputs;
        match k {
            OutputKind::Worked => o.worked_enabled,
            OutputKind::Matched => o.matched_enabled,
            OutputKind::Locked => o.locked_enabled,
            OutputKind::Invalid => o.invalid_enabled,
        }
    }

    fn output_path(&self, k: OutputKind) -> String {
        let o = &self.config.outputs;
        match k {
            OutputKind::Worked => o.worked_path.clone(),
            OutputKind::Matched => o.matched_path.clone(),
            OutputKind::Locked => o.locked_path.clone(),
            OutputKind::Invalid => o.invalid_path.clone(),
        }
    }

    fn toggle_output(&mut self, k: OutputKind, cx: &mut Context<Self>) {
        let o = &mut self.config.outputs;
        let slot = match k {
            OutputKind::Worked => &mut o.worked_enabled,
            OutputKind::Matched => &mut o.matched_enabled,
            OutputKind::Locked => &mut o.locked_enabled,
            OutputKind::Invalid => &mut o.invalid_enabled,
        };
        *slot = !*slot;
        let _ = self.config.save();
        cx.notify();
    }

    fn set_output_path(&mut self, k: OutputKind, path: String, cx: &mut Context<Self>) {
        let o = &mut self.config.outputs;
        let slot = match k {
            OutputKind::Worked => &mut o.worked_path,
            OutputKind::Matched => &mut o.matched_path,
            OutputKind::Locked => &mut o.locked_path,
            OutputKind::Invalid => &mut o.invalid_path,
        };
        *slot = path;
        let _ = self.config.save();
        self.log.info(format!("output path set: {}", self.output_path(k)));
        cx.notify();
    }

    fn browse_output(&mut self, k: OutputKind, cx: &mut Context<Self>) {
        let dir = crate::config::exe_dir();
        let current = self.output_path(k);
        let name = std::path::Path::new(&current)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("tokens.txt")
            .to_string();
        let rx = cx.prompt_for_new_path(&dir, Some(&name));
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(path))) = rx.await {
                let _ = this.update(cx, |this, cx| {
                    this.set_output_path(k, path.to_string_lossy().to_string(), cx);
                });
            }
        })
        .detach();
    }

    fn filter_value(&self, f: Filter) -> bool {
        let fl = &self.config.filters;
        match f {
            Filter::NitroTrial => fl.require_nitro_trial,
            Filter::Nitro => fl.require_nitro,
            Filter::Bio => fl.require_bio,
            Filter::Avatar => fl.require_avatar,
            Filter::Phone => fl.require_phone,
            Filter::Badges => fl.require_badges,
            Filter::PaymentSource => fl.require_payment_source,
            Filter::Connections => fl.require_connections,
            Filter::Mfa => fl.require_mfa,
            Filter::EmailVerified => fl.require_email_verified,
            Filter::Username => fl.require_username,
        }
    }

    fn toggle_filter(&mut self, f: Filter, cx: &mut Context<Self>) {
        let fl = &mut self.config.filters;
        let slot = match f {
            Filter::NitroTrial => &mut fl.require_nitro_trial,
            Filter::Nitro => &mut fl.require_nitro,
            Filter::Bio => &mut fl.require_bio,
            Filter::Avatar => &mut fl.require_avatar,
            Filter::Phone => &mut fl.require_phone,
            Filter::Badges => &mut fl.require_badges,
            Filter::PaymentSource => &mut fl.require_payment_source,
            Filter::Connections => &mut fl.require_connections,
            Filter::Mfa => &mut fl.require_mfa,
            Filter::EmailVerified => &mut fl.require_email_verified,
            Filter::Username => &mut fl.require_username,
        };
        *slot = !*slot;
        let _ = self.config.save();
        cx.notify();
    }

    fn set_view(&mut self, view: View, cx: &mut Context<Self>) {
        self.view = view;
        cx.notify();
    }

    fn copy_token(&self, token: String, cx: &mut Context<Self>) {
        cx.write_to_clipboard(ClipboardItem::new_string(token));
        self.log.info("copied token to clipboard");
        cx.notify();
    }

    fn copy_all(&self, cx: &mut Context<Self>) {
        let text = self
            .log
            .tail(2000)
            .iter()
            .map(whole_line)
            .collect::<Vec<_>>()
            .join("\n");
        cx.write_to_clipboard(ClipboardItem::new_string(text));
        self.log.info("copied all log lines to clipboard");
        cx.notify();
    }
}

impl Render for Root {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        sync_rows(&self.rows, &mut self.shown, self.log.retained());
        div()
            .flex()
            .flex_col()
            .size_full()
            .bg(theme::black())
            .text_color(theme::white())
            .font_family(MONO)
            .text_size(px(13.))
            .child(header(self.running(), self.status.clone(), self.stats, self.logo.clone()))
            .child(
                div()
                    .flex()
                    .flex_row()
                    .flex_1()
                    .min_h_0()
                    .child(self.left_panel(cx))
                    .child(self.results_panel(cx)),
            )
    }
}

fn header(
    running: bool,
    status: String,
    stats: StatsSnapshot,
    logo: Arc<RenderImage>,
) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_3()
        .pl(px(78.))
        .pr_4()
        .py_2()
        .bg(theme::panel())
        .border_b_1()
        .border_color(theme::border())
        .child(gpui::img(logo).w(px(26.)).h(px(26.)))
        .child(
            div()
                .text_size(px(16.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::cream())
                .child("DTC.rs"),
        )
        .child(div().text_size(px(11.)).text_color(theme::dim()).child("// v1.0"))
        .child(div().flex_1())
        .child(counter("MATCHED", stats.matched, theme::green()))
        .child(counter("VALID", stats.valid, theme::cream()))
        .child(counter("LOCKED", stats.locked, theme::yellow()))
        .child(counter("INVALID", stats.invalid, theme::red()))
        .child(counter("ERR", stats.errors, theme::dim()))
        .child(div().w(px(10.)))
        .child(status_dot(running, status, stats))
}

fn counter(label: &'static str, value: usize, color: gpui::Hsla) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .items_end()
        .child(div().text_size(px(9.)).text_color(theme::dim()).child(label))
        .child(
            div()
                .text_size(px(14.))
                .font_weight(FontWeight::BOLD)
                .text_color(color)
                .child(value.to_string()),
        )
}

fn status_dot(running: bool, status: String, stats: StatsSnapshot) -> impl IntoElement {
    let (color, label) = if running {
        let prog = if stats.total > 0 {
            format!("[ {}/{} ]", stats.done, stats.total)
        } else {
            "[ RUNNING ]".to_string()
        };
        (theme::yellow(), prog)
    } else if !status.is_empty() {
        (theme::green(), format!("[ {status} ]"))
    } else {
        (theme::dim(), "[ IDLE ]".to_string())
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(div().w(px(7.)).h(px(7.)).bg(color))
        .child(div().text_size(px(11.)).text_color(color).child(label))
}

impl Root {
    fn left_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let cfg = &self.config;
        let all_active = cfg.filters.match_mode.to_ascii_lowercase() != "any";

        div()
            .id("left-panel")
            .flex()
            .flex_col()
            .gap_3()
            .w(px(312.))
            .flex_shrink_0()
            .p_3()
            .bg(theme::panel())
            .border_r_1()
            .border_color(theme::border())
            .overflow_y_scroll()
            // INPUT
            .child(label("TOKENS"))
            .child(
                drop_zone(
                    "drop-tokens",
                    self.tokens.len(),
                    "tokens",
                    cx.listener(|this, paths: &ExternalPaths, _, cx| this.drop_tokens(paths, cx)),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(small_button(
                        "tok-clip",
                        "PASTE CLIPBOARD",
                        true,
                        cx.listener(|this, _, _, cx| this.tokens_from_clipboard(cx)),
                    ))
                    .child(small_button(
                        "tok-clear",
                        "CLEAR",
                        false,
                        cx.listener(|this, _, _, cx| this.clear_tokens(cx)),
                    )),
            )
            .child(label("PROXIES"))
            .child(
                drop_zone(
                    "drop-proxies",
                    self.proxies.len(),
                    "proxies",
                    cx.listener(|this, paths: &ExternalPaths, _, cx| this.drop_proxies(paths, cx)),
                ),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .gap_2()
                    .child(small_button(
                        "px-clip",
                        "PASTE CLIPBOARD",
                        true,
                        cx.listener(|this, _, _, cx| this.proxies_from_clipboard(cx)),
                    ))
                    .child(small_button(
                        "px-clear",
                        "CLEAR",
                        false,
                        cx.listener(|this, _, _, cx| this.clear_proxies(cx)),
                    )),
            )
            .child(toggle_row(
                "proxyless",
                "PROXYLESS",
                cfg.proxyless,
                cx.listener(|this, _, _, cx| this.toggle_proxyless(cx)),
            ))
            // THREADS
            .child(label("THREADS"))
            .child(stepper("threads", cfg.threads, cx))
            // OUTPUTS
            .child(label("OUTPUTS"))
            .child(output_row(
                "out-worked",
                "WORKED",
                self.output_enabled(OutputKind::Worked),
                &self.output_path(OutputKind::Worked),
                cx.listener(|this, _, _, cx| this.toggle_output(OutputKind::Worked, cx)),
                cx.listener(|this, _, _, cx| this.browse_output(OutputKind::Worked, cx)),
            ))
            .child(output_row(
                "out-matched",
                "FILTERED",
                self.output_enabled(OutputKind::Matched),
                &self.output_path(OutputKind::Matched),
                cx.listener(|this, _, _, cx| this.toggle_output(OutputKind::Matched, cx)),
                cx.listener(|this, _, _, cx| this.browse_output(OutputKind::Matched, cx)),
            ))
            .child(output_row(
                "out-locked",
                "LOCKED",
                self.output_enabled(OutputKind::Locked),
                &self.output_path(OutputKind::Locked),
                cx.listener(|this, _, _, cx| this.toggle_output(OutputKind::Locked, cx)),
                cx.listener(|this, _, _, cx| this.browse_output(OutputKind::Locked, cx)),
            ))
            .child(output_row(
                "out-invalid",
                "INVALID",
                self.output_enabled(OutputKind::Invalid),
                &self.output_path(OutputKind::Invalid),
                cx.listener(|this, _, _, cx| this.toggle_output(OutputKind::Invalid, cx)),
                cx.listener(|this, _, _, cx| this.browse_output(OutputKind::Invalid, cx)),
            ))
            // FILTERS
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(label("FILTERS"))
                    .child(toggle_pill(
                        "filters-enabled",
                        if cfg.filters.enabled { "ON" } else { "OFF" },
                        cfg.filters.enabled,
                        cx.listener(|this, _, _, cx| this.toggle_filters_enabled(cx)),
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_row()
                    .p_px()
                    .rounded_full()
                    .border_1()
                    .border_color(theme::border())
                    .bg(theme::raised())
                    .child(pill_segment(
                        "mode-all",
                        "ALL",
                        all_active,
                        cx.listener(|this, _, _, cx| this.set_match_mode("all", cx)),
                    ))
                    .child(pill_segment(
                        "mode-any",
                        "ANY",
                        !all_active,
                        cx.listener(|this, _, _, cx| this.set_match_mode("any", cx)),
                    )),
            )
            .child(checkbox("f-email", "Email verified", self.filter_value(Filter::EmailVerified), cx.listener(|this, _, _, cx| this.toggle_filter(Filter::EmailVerified, cx))))
            .child(checkbox("f-avatar", "Has avatar", self.filter_value(Filter::Avatar), cx.listener(|this, _, _, cx| this.toggle_filter(Filter::Avatar, cx))))
            .child(checkbox("f-phone", "Has phone", self.filter_value(Filter::Phone), cx.listener(|this, _, _, cx| this.toggle_filter(Filter::Phone, cx))))
            .child(checkbox("f-nitro", "Has Nitro", self.filter_value(Filter::Nitro), cx.listener(|this, _, _, cx| this.toggle_filter(Filter::Nitro, cx))))
            .child(checkbox("f-trial", "Nitro trial", self.filter_value(Filter::NitroTrial), cx.listener(|this, _, _, cx| this.toggle_filter(Filter::NitroTrial, cx))))
            .child(checkbox("f-badges", "Has badges", self.filter_value(Filter::Badges), cx.listener(|this, _, _, cx| this.toggle_filter(Filter::Badges, cx))))
            .child(checkbox("f-pay", "Payment source", self.filter_value(Filter::PaymentSource), cx.listener(|this, _, _, cx| this.toggle_filter(Filter::PaymentSource, cx))))
            .child(checkbox("f-conn", "Connections", self.filter_value(Filter::Connections), cx.listener(|this, _, _, cx| this.toggle_filter(Filter::Connections, cx))))
            .child(checkbox("f-bio", "Has bio", self.filter_value(Filter::Bio), cx.listener(|this, _, _, cx| this.toggle_filter(Filter::Bio, cx))))
            .child(checkbox("f-mfa", "2FA enabled", self.filter_value(Filter::Mfa), cx.listener(|this, _, _, cx| this.toggle_filter(Filter::Mfa, cx))))
            .child(checkbox("f-user", "Username pattern", self.filter_value(Filter::Username), cx.listener(|this, _, _, cx| this.toggle_filter(Filter::Username, cx))))
            .child(div().h(px(4.)))
            .child(run_button(
                self.running(),
                cx.listener(|this, _, _, cx| this.toggle_run(cx)),
            ))
    }

    fn results_panel(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let is_table = self.view == View::Table;
        let hint = if is_table {
            "click a row: copy token"
        } else {
            "click: value · right-click: whole line"
        };
        let body = if is_table {
            self.table_view(cx).into_any_element()
        } else {
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_h_0()
                .px_3()
                .child(
                    list(self.rows.clone(), cx.processor(Self::log_row))
                        .flex_1()
                        .min_h_0()
                        .py_2(),
                )
                .into_any_element()
        };

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .bg(theme::black())
            .child(
                div()
                    .flex()
                    .flex_row()
                    .items_center()
                    .gap_2()
                    .px_3()
                    .py_2()
                    .border_b_1()
                    .border_color(theme::border())
                    .child(
                        div()
                            .flex()
                            .flex_row()
                            .p_px()
                            .rounded_full()
                            .border_1()
                            .border_color(theme::border())
                            .bg(theme::raised())
                            .child(view_tab("tab-table", "TABLE", is_table, cx.listener(|this, _, _, cx| this.set_view(View::Table, cx))))
                            .child(view_tab("tab-log", "LOG", !is_table, cx.listener(|this, _, _, cx| this.set_view(View::Log, cx)))),
                    )
                    .child(div().flex_1())
                    .child(div().text_size(px(10.)).text_color(theme::dim()).child(hint))
                    .child(copy_button(cx.listener(|this, _, _, cx| this.copy_all(cx)))),
            )
            .child(body)
    }

    fn table_view(&self, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h_0()
            .child(table_header())
            .child(
                list(self.table_rows.clone(), cx.processor(Self::table_row))
                    .flex_1()
                    .min_h_0(),
            )
    }

    fn table_row(&mut self, seq: usize, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let rows = self.results.rows.lock().unwrap();
        let Some(row) = rows.get(seq) else {
            return div().into_any_element();
        };

        let (accent, tag) = match row.kind {
            ResultKind::Matched => (theme::green(), "MATCH"),
            ResultKind::Unmatched => (theme::dim(), "valid"),
            ResultKind::Locked => (theme::yellow(), "LOCK"),
        };
        let token = row.token.clone();

        let avatar = match row.avatar.clone() {
            Some(im) => img(im).w(px(28.)).h(px(28.)).rounded_full().into_any_element(),
            None => div()
                .w(px(28.))
                .h(px(28.))
                .rounded_full()
                .bg(theme::raised())
                .border_1()
                .border_color(theme::border())
                .into_any_element(),
        };

        let display = if row.display_name.is_empty() {
            "-".to_string()
        } else {
            row.display_name.clone()
        };
        let verified = format!(
            "email {}  phone {}",
            check_glyph(row.email_verified),
            check_glyph(row.phone_verified)
        );
        let mut info = format!("guilds {}  friends {}", na_i(row.guilds), na_i(row.friends));
        if row.badges > 0 {
            info.push_str(&format!("  · {} badges", row.badges));
        }
        let nitro_cell = if row.nitro_trial {
            format!("{} +trial", row.nitro)
        } else {
            row.nitro.clone()
        };
        let tok_short: String = token.chars().take(20).collect();

        div()
            .id(("trow", seq))
            .flex()
            .flex_row()
            .items_center()
            .gap_2()
            .px_3()
            .py(px(5.))
            .border_b_1()
            .border_color(theme::border())
            .cursor_pointer()
            .hover(|s| s.bg(theme::raised()))
            .on_click(cx.listener(move |this, _, _, cx| this.copy_token(token.clone(), cx)))
            // accent bar
            .child(div().w(px(3.)).h(px(26.)).bg(accent).rounded_sm())
            .child(avatar)
            // username + display
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w(px(150.))
                    .flex_shrink_0()
                    .child(
                        div()
                            .text_size(px(12.))
                            .text_color(theme::white())
                            .text_ellipsis()
                            .child(if row.username.is_empty() { "-".into() } else { row.username.clone() }),
                    )
                    .child(
                        div()
                            .text_size(px(10.))
                            .text_color(theme::dim())
                            .text_ellipsis()
                            .child(display),
                    ),
            )
            // created + tag
            .child(
                div()
                    .flex()
                    .flex_col()
                    .w(px(96.))
                    .flex_shrink_0()
                    .child(div().text_size(px(11.)).text_color(theme::cream()).child(row.created.clone()))
                    .child(div().text_size(px(9.)).text_color(accent).child(tag)),
            )
            // verified
            .child(
                div()
                    .w(px(150.))
                    .flex_shrink_0()
                    .text_size(px(11.))
                    .text_color(theme::lvl_info())
                    .child(verified),
            )
            // nitro
            .child(
                div()
                    .w(px(96.))
                    .flex_shrink_0()
                    .text_size(px(11.))
                    .text_color(if row.nitro == "None" { theme::dim() } else { theme::cream() })
                    .child(nitro_cell),
            )
            // info (guilds/friends)
            .child(
                div()
                    .w(px(150.))
                    .flex_shrink_0()
                    .text_size(px(11.))
                    .text_color(theme::lvl_info())
                    .child(info),
            )
            // token (flex, truncated)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(11.))
                    .text_color(theme::ts())
                    .text_ellipsis()
                    .child(format!("{tok_short}…")),
            )
            .into_any_element()
    }

    fn log_row(&mut self, seq: usize, _window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(entry) = self.log.entry(seq) else {
            return div().into_any_element();
        };
        let color = level_color(entry.level);
        let on_left = entry.clone();
        let on_right = entry.clone();

        div()
            .id(("log", seq))
            .flex()
            .flex_row()
            .items_start()
            .gap_2()
            .py(px(1.5))
            .cursor_pointer()
            .hover(|s| s.bg(theme::raised()))
            .on_click(cx.listener(move |this, _, _, cx| {
                let (text, note) = match extract_value(&on_left.message) {
                    Some(v) => {
                        let note = format!("copied value ({} chars)", v.len());
                        (v, note)
                    }
                    None => (whole_line(&on_left), "copied line to clipboard".to_string()),
                };
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                this.log.info(note);
                cx.notify();
            }))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, _, _, cx| {
                    cx.write_to_clipboard(ClipboardItem::new_string(whole_line(&on_right)));
                    this.log.info("copied line to clipboard");
                    cx.notify();
                }),
            )
            .child(div().flex_shrink_0().text_color(theme::ts()).child(entry.time))
            .child(
                div()
                    .flex_shrink_0()
                    .w(px(52.))
                    .text_color(color)
                    .child(format!("[{}]", entry.level.padded_label())),
            )
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_color(message_color(entry.level))
                    .child(entry.message),
            )
            .into_any_element()
    }
}

fn parse_lines(text: &str) -> Vec<String> {
    let mut seen = HashSet::new();
    text.lines()
        .map(|l| l.trim())
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .filter_map(|l| {
            let value = l.to_string();
            seen.insert(value.clone()).then_some(value)
        })
        .collect()
}

fn merge_lines(existing: &mut Vec<String>, text: &str) {
    let mut seen: HashSet<String> = existing.iter().cloned().collect();
    for line in parse_lines(text) {
        if seen.insert(line.clone()) {
            existing.push(line);
        }
    }
}

#[cfg(test)]
mod input_tests {
    use super::{merge_lines, parse_lines};

    #[test]
    fn trims_and_deduplicates_in_input_order() {
        assert_eq!(parse_lines(" a \n# comment\nb\na\n\n"), ["a", "b"]);
    }

    #[test]
    fn merges_without_repeating_existing_lines() {
        let mut lines = vec!["a".to_string()];
        merge_lines(&mut lines, "a\nb\nb\nc\n");
        assert_eq!(lines, ["a", "b", "c"]);
    }
}

fn clipboard_text(cx: &mut Context<Root>) -> Option<String> {
    cx.read_from_clipboard()
        .and_then(|item| item.text())
        .filter(|t| !t.trim().is_empty())
}

fn sync_rows(rows: &ListState, shown: &mut Range<usize>, retained: Range<usize>) -> bool {
    if *shown == retained {
        return false;
    }
    let evicted = retained.start.saturating_sub(shown.start).min(shown.len());
    let kept = shown.len() - evicted;
    let added = retained.len().saturating_sub(kept);
    if evicted > 0 {
        rows.splice(0..evicted, 0);
    }
    if added > 0 {
        rows.splice(kept..kept, added);
    }
    *shown = retained;
    true
}

fn sync_table(rows: &ListState, shown: &mut usize, total: usize) -> bool {
    if *shown == total {
        return false;
    }
    if total >= *shown {
        rows.splice(*shown..*shown, total - *shown);
    } else {
        // results were cleared / shrank — replace the whole set
        rows.splice(0..*shown, total);
    }
    *shown = total;
    true
}

fn table_header() -> impl IntoElement {
    let cell = |w: f32, text: &'static str| {
        div()
            .w(px(w))
            .flex_shrink_0()
            .text_size(px(9.))
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(theme::dim())
            .child(text)
    };
    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .px_3()
        .py(px(5.))
        .border_b_1()
        .border_color(theme::border_strong())
        .bg(theme::panel())
        // accent bar + avatar spacers
        .child(div().w(px(3.)).flex_shrink_0())
        .child(div().w(px(28.)).flex_shrink_0())
        .child(cell(150., "USERNAME"))
        .child(cell(96., "CREATED"))
        .child(cell(150., "VERIFIED"))
        .child(cell(96., "NITRO"))
        .child(cell(150., "INFO"))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(9.))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::dim())
                .child("TOKEN"),
        )
}

fn view_tab(
    id: &'static str,
    text: &'static str,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let tab = div()
        .id(id)
        .px_3()
        .py_px()
        .rounded_full()
        .text_size(px(10.))
        .cursor_pointer()
        .on_click(on_click)
        .child(text);
    if active {
        tab.bg(theme::cream()).text_color(theme::black())
    } else {
        tab.text_color(theme::dim())
    }
}

fn check_glyph(v: bool) -> &'static str {
    if v {
        "✓"
    } else {
        "✕"
    }
}

fn na_i(v: i64) -> String {
    if v < 0 {
        "-".to_string()
    } else {
        v.to_string()
    }
}

fn whole_line(entry: &Entry) -> String {
    format!("{} [{}] {}", entry.time, entry.level.label(), entry.message)
}

fn level_color(level: Level) -> gpui::Hsla {
    match level {
        Level::Info => theme::lvl_info(),
        Level::Success => theme::lvl_success(),
        Level::Warn => theme::lvl_warn(),
        Level::Error => theme::lvl_error(),
    }
}

fn message_color(level: Level) -> gpui::Hsla {
    match level {
        Level::Info => theme::white(),
        _ => level_color(level),
    }
}

fn extract_value(msg: &str) -> Option<String> {
    use std::sync::OnceLock;
    static RE: OnceLock<regex::Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        regex::Regex::new(r"[\w.+-]+@[\w.-]+\.\w+|https?://[^\s]+|[A-Za-z0-9._:/+-]{16,}").unwrap()
    });
    re.find_iter(msg)
        .map(|m| m.as_str().to_string())
        .max_by_key(String::len)
}

fn label(text: &'static str) -> impl IntoElement {
    div()
        .text_size(px(10.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(theme::dim())
        .child(text)
}

fn drop_zone(
    id: &'static str,
    count: usize,
    kind: &'static str,
    on_drop: impl Fn(&ExternalPaths, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let (text, color) = if count > 0 {
        (format!("{count} {kind} loaded"), theme::cream())
    } else {
        (format!("drop {kind} file here"), theme::ts())
    };
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(46.))
        .rounded_md()
        .border_1()
        .border_color(theme::border_strong())
        .bg(theme::raised())
        .text_size(px(11.))
        .text_color(color)
        .drag_over::<ExternalPaths>(|s, _, _, _| s.border_color(theme::border_active()).bg(theme::panel()))
        .on_drop(on_drop)
        .child(text)
}

fn small_button(
    id: &'static str,
    text: &'static str,
    primary: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let base = div()
        .id(id)
        .flex_1()
        .py_1()
        .rounded_sm()
        .border_1()
        .border_color(theme::border())
        .text_size(px(10.))
        .text_center()
        .cursor_pointer()
        .on_click(on_click)
        .child(text);
    if primary {
        base.bg(theme::raised())
            .text_color(theme::cream())
            .hover(|s| s.border_color(theme::border_active()))
    } else {
        base.text_color(theme::dim()).hover(|s| s.text_color(theme::white()))
    }
}

fn toggle_row(
    id: &'static str,
    text: &'static str,
    on: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .child(div().text_size(px(12.)).text_color(theme::white()).child(text))
        .child(toggle_pill(id, if on { "ON" } else { "OFF" }, on, on_click))
}

#[allow(clippy::too_many_arguments)]
fn output_row(
    id: &'static str,
    name: &'static str,
    enabled: bool,
    path: &str,
    on_toggle: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
    on_browse: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    // Show just the file name to keep the row compact; the full (possibly absolute)
    // path is still what's saved and used.
    let file = std::path::Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
        .to_string();

    // enable checkbox
    let box_el = div()
        .w(px(14.))
        .h(px(14.))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .rounded_sm()
        .border_1()
        .border_color(if enabled { theme::cream() } else { theme::border_strong() })
        .bg(if enabled { theme::cream() } else { theme::raised() });
    let box_el = if enabled {
        box_el.child(
            div()
                .text_size(px(10.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::black())
                .child("x"),
        )
    } else {
        box_el
    };

    div()
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .child(
            div()
                .id(SharedString::from(format!("{id}-tog")))
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .flex_shrink_0()
                .cursor_pointer()
                .on_click(on_toggle)
                .child(box_el)
                .child(
                    div()
                        .w(px(54.))
                        .text_size(px(10.))
                        .text_color(if enabled { theme::white() } else { theme::dim() })
                        .child(name),
                ),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .text_size(px(10.))
                .text_color(theme::lvl_info())
                .text_ellipsis()
                .child(file),
        )
        .child(
            div()
                .id(SharedString::from(format!("{id}-browse")))
                .flex_shrink_0()
                .px_2()
                .py_px()
                .rounded_sm()
                .border_1()
                .border_color(theme::border())
                .bg(theme::raised())
                .text_color(theme::cream())
                .text_size(px(11.))
                .cursor_pointer()
                .hover(|s| s.border_color(theme::border_active()))
                .on_click(on_browse)
                .child("…"),
        )
}

fn toggle_pill(
    id: &'static str,
    text: &'static str,
    on: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let pill = div()
        .id(id)
        .px_2()
        .py_px()
        .rounded_full()
        .text_size(px(10.))
        .cursor_pointer()
        .on_click(on_click)
        .child(text);
    if on {
        pill.bg(theme::green()).text_color(theme::black())
    } else {
        pill.border_1().border_color(theme::border()).text_color(theme::dim())
    }
}

fn checkbox(
    id: &'static str,
    text: &'static str,
    checked: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let box_el = div()
        .w(px(15.))
        .h(px(15.))
        .flex()
        .items_center()
        .justify_center()
        .rounded_sm()
        .border_1()
        .border_color(if checked { theme::cream() } else { theme::border_strong() })
        .bg(if checked { theme::cream() } else { theme::raised() });
    let box_el = if checked {
        box_el.child(
            div()
                .text_size(px(11.))
                .font_weight(FontWeight::BOLD)
                .text_color(theme::black())
                .child("x"),
        )
    } else {
        box_el
    };
    div()
        .id(id)
        .flex()
        .flex_row()
        .items_center()
        .gap_2()
        .py_px()
        .cursor_pointer()
        .on_click(on_click)
        .child(box_el)
        .child(
            div()
                .text_size(px(12.))
                .text_color(if checked { theme::white() } else { theme::dim() })
                .child(text),
        )
}

fn pill_segment(
    id: &'static str,
    label: &'static str,
    active: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let seg = div()
        .id(id)
        .flex_1()
        .px_2()
        .py_1()
        .rounded_full()
        .text_size(px(11.))
        .text_center()
        .cursor_pointer()
        .on_click(on_click)
        .child(label);
    if active {
        seg.bg(theme::cream()).text_color(theme::black())
    } else {
        seg.text_color(theme::dim())
    }
}

fn stepper(name: &'static str, value: usize, cx: &mut Context<Root>) -> impl IntoElement {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .child(div().text_size(px(12.)).text_color(theme::white()).child(name))
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_1()
                .child(step_btn("dec", name, "-", -1, cx))
                .child(
                    div()
                        .w(px(30.))
                        .text_center()
                        .text_color(theme::cream())
                        .child(value.to_string()),
                )
                .child(step_btn("inc", name, "+", 1, cx)),
        )
}

fn step_btn(
    kind: &'static str,
    name: &'static str,
    glyph: &'static str,
    delta: i64,
    cx: &mut Context<Root>,
) -> impl IntoElement {
    div()
        .id(SharedString::from(format!("{kind}-{name}")))
        .w(px(22.))
        .h(px(22.))
        .border_1()
        .border_color(theme::border())
        .bg(theme::raised())
        .text_color(theme::white())
        .text_center()
        .cursor_pointer()
        .hover(|s| s.bg(theme::cream()).text_color(theme::black()))
        .on_click(cx.listener(move |this, _, _, cx| this.bump_threads(delta, cx)))
        .child(glyph)
}

fn copy_button(
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id("copy-all")
        .px_2()
        .py_px()
        .border_1()
        .border_color(theme::border())
        .bg(theme::raised())
        .text_color(theme::cream())
        .text_size(px(10.))
        .cursor_pointer()
        .hover(|s| s.border_color(theme::border_active()))
        .on_click(on_click)
        .child("COPY ALL")
}

fn run_button(
    running: bool,
    on_click: impl Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    let (bg, fg, label) = if running {
        (theme::red(), theme::white(), "[ STOP ]")
    } else {
        (theme::green(), theme::black(), "[ CHECK ]")
    };
    div()
        .id("run")
        .w_full()
        .py_2()
        .rounded_md()
        .bg(bg)
        .text_color(fg)
        .text_center()
        .font_weight(FontWeight::BOLD)
        .cursor_pointer()
        .on_click(on_click)
        .child(label)
}
