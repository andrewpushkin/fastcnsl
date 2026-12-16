//! The Options window, built from gpui-kit's settings components.
//!
//! It shows the settings as the app has them (`OptionsState`, refreshed by
//! the host before each frame through the [`Bridge`] global) and turns
//! every change into an [`Op`]: an [`Action`] the app performs, as the menu
//! and shortcuts do, or a change to the settings, saved to config.toml at
//! once. The host carries the ops out before drawing the next frame.

use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::setting::{NumberFieldOptions, SettingField, SettingGroup, SettingItem, SettingPage, Settings, SettingsState};
use gpui_kit::component::{ActiveTheme as _, IconName, Sizable as _, StyledExt as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AnyWeakEntity, App, Axis, BorrowAppContext as _, Div, ElementId, Entity, FocusHandle, Global, Hsla, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, SharedString, StatefulInteractiveElement, Styled, div, px, relative, rgb,
};

use crate::ai::Provider;
use crate::chrome::{Action, OptionsState};
use crate::config::{Antialiasing, Config, LineNumbers, TabPosition, ThemeMode};
use crate::shortcuts::{self, Command};

/// Something the Options window asks of the app.
pub enum Op {
    Do(Action),
    Set(Box<dyn FnOnce(&mut Config)>),
}

/// What the Options window shows, and what it asked for since the host
/// last looked.
#[derive(Default)]
pub struct Bridge {
    pub state: OptionsState,
    pub ops: Vec<Op>,
    /// The host, to tell it there is something to do.
    pub host: Option<AnyWeakEntity>,
}

impl Global for Bridge {}

fn state(cx: &App) -> &OptionsState {
    &cx.global::<Bridge>().state
}

/// Queues `op` and wakes the host.
fn send(cx: &mut App, op: Op) {
    let host = cx.update_global::<Bridge, _>(|b, _| {
        b.ops.push(op);
        b.host.clone()
    });
    if let Some(host) = host.and_then(|h| h.upgrade()) {
        cx.notify(host.entity_id());
    }
}

fn act(cx: &mut App, action: Action) {
    send(cx, Op::Do(action));
}

fn set(cx: &mut App, change: impl FnOnce(&mut Config) + 'static) {
    send(cx, Op::Set(Box::new(change)));
}

fn choices<T: Copy>(list: &[(&'static str, &'static str, T)]) -> Vec<(SharedString, SharedString)> {
    list.iter().map(|(k, label, _)| (SharedString::from(*k), SharedString::from(*label))).collect()
}

fn key_of<T: Copy + PartialEq>(list: &[(&'static str, &'static str, T)], v: T) -> SharedString {
    list.iter().find(|(_, _, x)| *x == v).map_or("", |(k, _, _)| k).into()
}

fn value_of<T: Copy>(list: &[(&'static str, &'static str, T)], k: &str) -> Option<T> {
    list.iter().find(|(key, _, _)| *key == k).map(|(_, _, v)| *v)
}

const THEMES: &[(&str, &str, ThemeMode)] = &[("system", "System", ThemeMode::System), ("dark", "Dark", ThemeMode::Dark), ("light", "Light", ThemeMode::Light)];
const LINE_NUMBERS: &[(&str, &str, LineNumbers)] =
    &[("command", "Per command", LineNumbers::Command), ("tab", "Per tab", LineNumbers::Tab), ("off", "Off", LineNumbers::Off)];
const TAB_POSITIONS: &[(&str, &str, TabPosition)] = &[("top", "Top", TabPosition::Top), ("left", "Left", TabPosition::Left)];
const SMOOTHING: &[(&str, &str, Antialiasing)] =
    &[("auto", "Auto", Antialiasing::Auto), ("subpixel", "ClearType", Antialiasing::Subpixel), ("grayscale", "Grayscale", Antialiasing::Grayscale)];
const BOLD: &[(&str, &str, bool)] = &[("bold", "Bold", false), ("bright", "Bold and bright", true)];
const PROVIDERS: &[(&str, &str, Provider)] = &[
    ("off", "Off", Provider::Off),
    ("openai", "ChatGPT", Provider::OpenAi),
    ("xai", "Grok", Provider::Xai),
    ("anthropic", "Claude with API key", Provider::Anthropic),
    ("claude-code", "Claude with Claude Code", Provider::ClaudeCode),
    ("openrouter", "OpenRouter", Provider::OpenRouter),
    ("custom", "Custom", Provider::Custom),
];

/// A dropdown over `list` showing `get` and setting through `put`.
fn pick<T: Copy + PartialEq + 'static>(
    list: &'static [(&'static str, &'static str, T)],
    get: fn(&OptionsState) -> T,
    put: fn(&mut App, T),
    default: T,
) -> SettingField<SharedString> {
    SettingField::dropdown(choices(list), move |cx| key_of(list, get(state(cx))), move |k, cx| {
        if let Some(v) = value_of(list, &k) {
            put(cx, v);
        }
    })
    .default_value(key_of(list, default))
}

fn on_off(get: fn(&OptionsState) -> bool, put: fn(&mut App, bool), default: bool) -> SettingField<bool> {
    SettingField::switch(move |cx| get(state(cx)), move |v, cx| put(cx, v)).default_value(default)
}

fn dim(text: impl Into<SharedString>, cx: &App) -> Div {
    div().text_sm().text_color(cx.theme().muted_foreground).child(text.into())
}

fn button(id: impl Into<ElementId>, label: impl Into<SharedString>, action: Action) -> Button {
    Button::new(id).label(label).small().outline().on_click(move |_, _, cx| act(cx, action))
}

fn general(d: &Config) -> SettingPage {
    SettingPage::new("General")
        .icon(IconName::Settings)
        .resettable(true)
        .group(
            SettingGroup::new()
                .title("Appearance")
                .item(SettingItem::new("Theme", pick(THEMES, |s| s.theme, |cx, v| act(cx, Action::Theme(v)), d.theme)))
                .item(
                    SettingItem::new("Code highlighting", on_off(|s| s.code_highlight, |cx, v| act(cx, Action::CodeHighlight(v)), d.code_highlight))
                        .description("Colours source code printed by cat, head, tail and bat."),
                )
                .item(SettingItem::new(
                    "Line numbers",
                    pick(LINE_NUMBERS, |s| s.line_numbers, |cx, v| act(cx, Action::LineNumbers(v)), d.line_numbers),
                ))
                .item(SettingItem::new("Tabs", pick(TAB_POSITIONS, |s| s.tab_position, |cx, v| act(cx, Action::TabPosition(v)), d.tab_position))),
        )
        .group(
            SettingGroup::new().title("Settings file").item(SettingItem::new(
                "config.toml",
                SettingField::render(|_, _, _| button("open-config", "Open config.toml", Action::OpenSettingsFile)),
            )),
        )
}

fn font(d: &Config, now: &OptionsState) -> SettingPage {
    let mut text = SettingGroup::new()
        .title("Text")
        .item(
            SettingItem::new(
                "Size",
                SettingField::number_input(
                    NumberFieldOptions { min: 4.0, max: 96.0, step: 1.0 },
                    |cx| state(cx).font_size as f64,
                    |v, cx| set(cx, move |c| c.font_size = v as f32),
                )
                .default_value(d.font_size as f64),
            )
            .description("Points. Ctrl+= and Ctrl+- zoom just the tab."),
        )
        .item(
            SettingItem::new(
                "Line height",
                SettingField::number_input(
                    NumberFieldOptions { min: 0.8, max: 3.0, step: 0.1 },
                    // In tenths: as f32 widened, 1.2 would read 1.2000000476837158.
                    |cx| (f64::from(state(cx).line_height) * 10.0).round() / 10.0,
                    |v, cx| set(cx, move |c| c.line_height = ((v * 10.0).round() / 10.0) as f32),
                )
                .default_value(d.line_height as f64),
            )
            .description("× the font size."),
        )
        .item(SettingItem::new("Bold text", pick(BOLD, |s| s.bold_is_bright, |cx, v| act(cx, Action::BoldIsBright(v)), d.bold_is_bright)));
    if cfg!(windows) {
        text = text.item(SettingItem::new("Smoothing", pick(SMOOTHING, |s| s.antialiasing, |cx, v| act(cx, Action::Antialiasing(v)), d.antialiasing)));
    }
    let families: Vec<(SharedString, SharedString)> = now.font_families.iter().map(|f| (f.into(), f.into())).collect();
    let note = if now.font_family.eq_ignore_ascii_case(&now.font_in_use) {
        "Monospace fonts installed on this computer.".to_owned()
    } else {
        format!("{} is not installed: using {}.", now.font_family, now.font_in_use)
    };
    SettingPage::new("Font")
        .icon(IconName::ALargeSmall)
        .resettable(true)
        .group(
            SettingGroup::new().title("Family").item(
                SettingItem::new(
                    "Font",
                    SettingField::scrollable_dropdown(families, |cx| state(cx).font_family.clone().into(), |v, cx| {
                        set(cx, move |c| c.font_family = v.to_string())
                    })
                    .default_value(SharedString::from(d.font_family.clone())),
                )
                .description(note),
            ),
        )
        .group(text)
}

fn keyboard() -> SettingPage {
    let commands = SettingGroup::new()
        .title("Commands")
        .description("Click a shortcut, then press the new keys: Esc cancels, Backspace clears.")
        .items(Command::ALL.iter().map(|&cmd| {
            SettingItem::new(
                cmd.label(),
                SettingField::render(move |_, _, cx| {
                    let s = state(cx);
                    let waiting = s.capturing == Some(cmd);
                    let keys = if waiting { "Press keys…".to_owned() } else { s.keys.keys_text(cmd) };
                    let keys = if keys.is_empty() { "None".to_owned() } else { keys };
                    h_flex()
                        .gap_1()
                        .child(
                            Button::new(("keys", cmd as usize))
                                .label(keys)
                                .small()
                                .when(waiting, |b| b.primary())
                                .when(!waiting, |b| b.outline())
                                .on_click(move |_, _, cx| act(cx, Action::Rebind(cmd))),
                        )
                        .when(!s.keys.is_default(cmd), |row| {
                            row.child(
                                Button::new(("reset-key", cmd as usize))
                                    .icon(IconName::Undo2)
                                    .small()
                                    .ghost()
                                    .tooltip("Back to the default")
                                    .on_click(move |_, _, cx| act(cx, Action::ResetKey(cmd))),
                            )
                        })
                }),
            )
        }))
        .footer(|_, _| h_flex().justify_end().child(button("reset-keys", "Reset all", Action::ResetKeys)));
    let fixed = SettingGroup::new().title("Fixed").items(shortcuts::fixed().into_iter().map(|(keys, what)| {
        SettingItem::new(what, SettingField::render(move |_, _, _| h_flex().gap_1().children(keys.split(" / ").map(|k| Kbd::label(k.to_owned())))))
    }));
    SettingPage::new("Keyboard shortcuts").icon(IconName::SquareTerminal).group(commands).group(fixed)
}

fn logging(d: &Config) -> SettingPage {
    SettingPage::new("Logging")
        .icon(IconName::Folder)
        .resettable(true)
        .group(
            SettingGroup::new()
                .title("Files")
                .item(
                    SettingItem::new(
                        "Folder",
                        SettingField::input(|cx| state(cx).log_folder.clone().into(), |v, cx| set(cx, move |c| c.log_folder = v.trim().to_owned()))
                            .default_value(SharedString::from(d.log_folder.clone())),
                    )
                    .description("Where saved and logged text goes; empty for the default.")
                    .layout(Axis::Vertical),
                )
                .item(SettingItem::new("", SettingField::render(|_, _, _| button("open-logs", "Open folder", Action::OpenLogFolder)))),
        )
        .group(
            SettingGroup::new()
                .title("Logging")
                .item(SettingItem::new("Log new tabs", on_off(|s| s.log_new_tabs, |cx, v| act(cx, Action::LogNewTabs(v)), d.log_new_tabs)))
                .item(SettingItem::new("Timestamps", on_off(|s| s.log_timestamps, |cx, v| act(cx, Action::LogTimestamps(v)), d.log_timestamps)))
                .footer(|_, cx| dim("Right-click a tab to save its text or log it to a file.", cx)),
        )
}

/// The AI page's account and key rows for the chosen provider.
fn ai_account(cx: &App) -> AnyElement {
    let s = state(cx);
    let p = s.ai_provider;
    let grok = p == Provider::Xai;
    let mut col = v_flex().gap_2();
    if p == Provider::OpenAi || grok {
        if s.ai_signing_in {
            let text = match &s.ai_sign_in_code {
                Some(code) => format!("Enter code {code} at accounts.x.ai"),
                None if grok => "Asking xAI for a code…".to_owned(),
                None => "Waiting for the browser…".to_owned(),
            };
            col = col.child(
                h_flex()
                    .gap_2()
                    .child(div().text_sm().child(text))
                    .when(s.ai_sign_in_code.is_some(), |r| r.child(button("ai-open-page", "Open page", Action::AiOpenSignInPage)))
                    .child(button("ai-cancel", "Cancel", Action::AiSignIn)),
            );
        } else if let Some(email) = &s.ai_account {
            let who = if email.is_empty() { "Signed in".to_owned() } else { email.clone() };
            col = col.child(div().text_sm().child(format!("{who} · using your {} plan", p.label()))).child(
                h_flex()
                    .gap_2()
                    .when(!grok, |r| r.child(button("ai-usage", "Manage usage", Action::AiManageUsage)))
                    .child(button("ai-sign-out", "Sign out", Action::AiSignOut)),
            );
        } else {
            let (label, plan) =
                if grok { ("Continue with Grok", "Uses your SuperGrok or X Premium plan.") } else { ("Continue with ChatGPT", "Uses your Plus or Pro plan.") };
            col = col
                .child(h_flex().child(Button::new("ai-sign-in").label(label).small().primary().on_click(|_, _, cx| act(cx, Action::AiSignIn))))
                .child(dim(plan, cx));
        }
    }
    if p == Provider::ClaudeCode {
        col = col
            .child(div().text_sm().child("Your installed Claude Code and its sign-in (Pro or Max plan)."))
            .child(dim("fastcnsl runs claude -p and never sees the sign-in. Test checks it.", cx));
    } else if p != Provider::Off {
        let key = if s.ai_account.is_some() {
            "API key: not used while signed in".to_owned()
        } else {
            match (&s.ai_key, s.ai_key_env) {
                (Some(k), _) => format!("API key: {k}"),
                (None, Some(var)) => format!("API key: from {var}"),
                (None, None) if p == Provider::Custom => "API key: none (a local server needs none)".to_owned(),
                (None, None) => "API key: not set".to_owned(),
            }
        };
        let row = h_flex().gap_2().child(div().text_sm().child(key));
        let row = if s.ai_account.is_some() {
            row
        } else if p == Provider::OpenRouter && s.ai_signing_in {
            row.child(dim("Waiting for the browser…", cx)).child(button("ai-cancel-or", "Cancel", Action::AiSignIn))
        } else {
            row.when(p == Provider::OpenRouter && s.ai_key.is_none(), |r| r.child(button("ai-or-sign-in", "Sign in with OpenRouter", Action::AiSignIn)))
                .child(button("ai-paste", "Paste key", Action::AiPasteKey))
                .when(s.ai_key.is_some(), |r| r.child(button("ai-remove", "Remove", Action::AiRemoveKey)))
        };
        col = col.child(row);
        if p == Provider::OpenRouter {
            col = col.child(dim("openrouter/free picks a free model each time; models ending in :free are free too.", cx));
        }
    }
    col.into_any_element()
}

/// The chosen model: a list once the provider has sent one.
fn ai_model(now: &OptionsState) -> SettingItem {
    if now.ai_models.is_empty() {
        return SettingItem::new(
            "Model",
            SettingField::render(|_, _, cx| {
                let s = state(cx);
                div().text_sm().child(if s.ai_model.is_empty() { "none chosen".to_owned() } else { s.ai_model.clone() })
            }),
        );
    }
    let models: Vec<(SharedString, SharedString)> = now.ai_models.iter().map(|m| (m.into(), m.into())).collect();
    SettingItem::new(
        "Model",
        SettingField::scrollable_dropdown(models, |cx| state(cx).ai_model.clone().into(), |v, cx| {
            if let Some(i) = state(cx).ai_models.iter().position(|m| *m == v.as_ref()) {
                act(cx, Action::AiModel(i));
            }
        }),
    )
}

fn ai(d: &Config, now: &OptionsState) -> SettingPage {
    let status = SettingItem::render(|_, _, cx| {
        let s = state(cx);
        let text = match (s.ai_provider, crate::chrome::ai_missing(s)) {
            (Provider::Off, _) => "AI is off. Pick a provider to fix commands with AI; OpenRouter has free models.".to_owned(),
            (_, Some(what)) => format!("Chosen, but not ready: {what}."),
            (_, None) => format!("In use · model {}", s.ai_model),
        };
        dim(text, cx)
    });
    SettingPage::new("AI").icon(IconName::Bot).group(
        SettingGroup::new()
            .title("Provider")
            .description("Fix sends your recent commands and the output the AI asks for.")
            .item(SettingItem::new("Provider", pick(PROVIDERS, |s| s.ai_provider, |cx, v| act(cx, Action::AiProvider(v)), d.ai.provider)))
            .item(status)
            .item(SettingItem::new("Account", SettingField::render(|_, _, cx| ai_account(cx))))
            .item(
                SettingItem::new(
                    "Address",
                    SettingField::input(|cx| state(cx).ai_base_url.clone().into(), |v, cx| set(cx, move |c| c.ai.base_url = v.trim().to_owned())),
                )
                .description("Custom provider only: an OpenAI-compatible server, such as http://localhost:11434/v1.")
                .layout(Axis::Vertical),
            )
            .item(ai_model(now))
            .item(SettingItem::new(
                "",
                SettingField::render(|_, _, cx| {
                    let status = state(cx).ai_status.clone();
                    h_flex().gap_2().when(!status.is_empty(), |r| r.child(dim(status, cx))).child(button("ai-test", "Test", Action::AiTest))
                }),
            )),
    )
}

/// The page the app asks the window to show, as gpui-kit counts them.
pub fn page_index(page: crate::chrome::OptionsPage) -> usize {
    use crate::chrome::OptionsPage as P;
    match page {
        P::General => 0,
        P::Ai => 4,
    }
}

/// The pages, with the lists (fonts, models) `now` has.
pub fn settings(state: &Entity<SettingsState>, now: &OptionsState) -> Settings {
    let d = Config::default();
    Settings::new("options").state(state).sidebar_width(px(250.)).pages([general(&d), font(&d, now), keyboard(), logging(&d), ai(&d, now)])
}

/// The Options window over the terminal: a dimmed backdrop (a click on it
/// closes the window) and the panel with its title, × and the settings.
pub fn overlay(state: &Entity<SettingsState>, focus: &FocusHandle, cx: &App) -> AnyElement {
    let mut backdrop: Hsla = rgb(0x000000).into();
    backdrop.a = 0.45;
    div()
        .id("options-backdrop")
        .absolute()
        .inset_0()
        .flex()
        .items_center()
        .justify_center()
        .bg(backdrop)
        .on_click(|_, _, cx| act(cx, Action::ClosePanel))
        .child(
            v_flex()
                .id("options")
                .track_focus(focus)
                .w(px(860.))
                .max_w(relative(0.95))
                .h(relative(0.88))
                .rounded(px(8.))
                .border_1()
                .border_color(cx.theme().border)
                .bg(cx.theme().background)
                .text_color(cx.theme().foreground)
                .overflow_hidden()
                .occlude()
                .on_click(|_, _, cx| cx.stop_propagation())
                .on_key_down(|ev: &KeyDownEvent, _, cx| {
                    if ev.keystroke.key == "escape" {
                        act(cx, Action::ClosePanel);
                        cx.stop_propagation();
                    }
                })
                .child(
                    h_flex()
                        .justify_between()
                        .px(px(16.))
                        .py(px(10.))
                        .border_b_1()
                        .border_color(cx.theme().border)
                        .child(div().text_lg().font_semibold().child("Options"))
                        .child(Button::new("options-close").ghost().xsmall().icon(IconName::Close).on_click(|_, _, cx| act(cx, Action::ClosePanel))),
                )
                .child(div().flex_1().min_h_0().child(settings(state, &cx.global::<Bridge>().state))),
        )
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_keys_and_values_round_trip() {
        for &(k, _, v) in THEMES {
            assert_eq!(key_of(THEMES, v), k);
            assert_eq!(value_of(THEMES, k), Some(v));
        }
        for &(k, _, v) in PROVIDERS {
            assert_eq!(value_of(PROVIDERS, k), Some(v));
        }
        assert_eq!(value_of(TAB_POSITIONS, "nowhere"), None);
    }

    #[test]
    fn every_page_has_an_index() {
        use crate::chrome::OptionsPage as P;
        let all = [P::General, P::Ai].map(page_index);
        assert_eq!(all, [0, 4]);
    }
}
