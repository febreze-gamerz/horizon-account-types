//! Settings' Account card in the glass look, as the mockup's: who plays now (a big head, the
//! name, how), and the Microsoft card beside it with its white Sign in with Microsoft button.
//!
//! Not in the mockup, kept in its patterns: the Microsoft accounts already signed in (in the
//! Microsoft card, with Play as, Refresh and Sign out), the sign-in's code, progress and problems.

use super::*;
use crate::glass_ui::{self as ui, white, Tone};
use horizon_theme::glass::{ink, radius};

impl Launcher {
    pub(super) fn glass_account(&mut self, cx: &mut Context<Self>) -> Div {
        let wide = self.window_width >= crate::glass_home::WIDE;
        // Signed out, "who plays" would only repeat the Microsoft card's call to sign in.
        if self.accounts.selected().is_none() {
            let microsoft = self.glass_microsoft_card(cx);
            let alternate = self.glass_alternate_accounts(cx);
            return div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(microsoft.w_full())
                .child(alternate);
        }
        let left = self.glass_who_plays();
        let right = self.glass_microsoft_card(cx);
        let accounts = self.glass_alternate_accounts(cx);
        let main = if wide {
            div()
                .flex()
                .flex_row()
                .gap(px(8.))
                .child(left.flex_1().min_w(px(280.)).p(px(20.)))
                .child(right.flex_none().w(px(360.)))
        } else {
            div()
                .flex()
                .flex_col()
                .gap(px(16.))
                .child(left.w_full().min_w_0().p(px(20.)))
                .child(right.w_full())
        };
        div().flex().flex_col().gap(px(16.)).child(main).child(accounts)
    }

    /// The player now.
    fn glass_who_plays(&self) -> Div {
        let t = self.theme;
        let (uuid, name, status) = match self.accounts.selected() {
            Some(a) => (
                Some(a.uuid.clone()),
                a.name.clone(),
                (
                    if a.kind.is_microsoft() { Tone::Live } else { Tone::Off },
                    tr(match a.kind {
                        account::AccountKind::Microsoft => "Microsoft account · online servers too",
                        account::AccountKind::Offline => "Offline account · offline-mode servers only",
                        account::AccountKind::Ely => "Ely.by account · Ely.by servers",
                    }),
                ),
            ),
            None => (
                None,
                tr("Sign in with Microsoft").to_string(),
                (Tone::Off, tr(account::NEEDS_OWNER)),
            ),
        };
        let head = div()
            .flex_none()
            .size(px(56.))
            .rounded(px(14.))
            .overflow_hidden()
            .child(
                self.profile_heads
                    .draw(uuid.as_deref(), 56., self.scale, &t),
            );
        let header = div().flex().items_center().gap(px(16.)).child(head).child(
            div()
                .flex()
                .flex_col()
                .min_w_0()
                .gap(px(10.))
                .child(
                    div()
                        .font_family(horizon_theme::glass::DISPLAY_FONT)
                        .font_weight(FontWeight::SEMIBOLD)
                        // A compact summary: the top bar and the account rows name the
                        // player too, so this is no page headline.
                        .text_size(px(22.))
                        .line_height(px(28.))
                        .text_color(white(ink::FULL))
                        .truncate()
                        .child(name),
                )
                .child(
                    div()
                        .flex()
                        .items_start()
                        .gap(px(8.))
                        .child(ui::dot(status.0).mt(px(7.)))
                        .child(
                            ui::text(14., FontWeight::NORMAL, 0.65)
                                .flex_1()
                                .min_w_0()
                                .line_height(px(21.))
                                .child(status.1),
                        ),
                ),
        );

        div().flex().flex_col().child(header)
    }

    /// The Microsoft card: the accounts signed in here, then adding one (the mockup's card).
    fn glass_microsoft_card(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let has_accounts = !self.accounts.accounts.is_empty();
        let (rows, _) = if has_accounts {
            ui::flat_rows(|| self.microsoft_rows(cx))
        } else {
            (div(), 0)
        };
        let (title, detail, action) = self.sign_in_parts(cx);
        let configured = account::client_id().is_some();
        let idle = self.sign_in_state.is_none()
            || matches!(self.sign_in_state, Some(SignInState::Done(_)));
        let first = !has_accounts && self.sign_in_target.is_none();
        let heading = if first {
            tr("Play online with your Microsoft account").to_string()
        } else {
            title
        };
        let note: AnyElement = if first && configured && self.sign_in_state.is_none() {
            div()
                .child(tr(
                    "Sign in with the account that owns Minecraft: Java Edition. Your name and \
                     skin come along to online servers, like in other launchers.",
                ))
                .into_any_element()
        } else {
            detail.into_any_element()
        };
        // Adding an account is the mockup's white button; signing one in again, the code and
        // the waiting keep their own buttons.
        let button: Option<AnyElement> = if configured && idle && self.sign_in_target.is_none() {
            Some(
                keyboard(
                    div()
                        .id("glass-sign-in")
                        .flex()
                        .items_center()
                        .justify_center()
                        .gap(px(10.))
                        .h(px(48.))
                        .w_full()
                        .mt(px(24.))
                        .rounded(px(radius::ROW))
                        .bg(gpui::white())
                        // On a light plate, Microsoft's white button keeps an edge.
                        .when(ui::light(), |d| d.border_1().border_color(ui::white(0.15)))
                        .cursor_pointer()
                        .hover(|s| s.opacity(0.9))
                        .font_family(horizon_theme::glass::FONT)
                        .text_size(px(15.))
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(gpui::rgb(0x100a1f))
                        .child(microsoft::logo(18.))
                        .child(tr("Sign in with Microsoft")),
                    &t,
                )
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    this.start_sign_in();
                    cx.notify();
                }))
                .into_any_element(),
            )
        } else {
            action.map(|a| div().mt(px(20.)).child(a).into_any_element())
        };
        div()
            .flex()
            .flex_col()
            .rounded(px(16.))
            .bg(white(0.045))
            .border_1()
            .border_color(white(ui::edge::REST))
            .p(px(24.))
            .when(has_accounts, |d| {
                d.child(rows.mx(px(-16.)).mt(px(-16.)).mb(px(16.)))
            })
            .child(microsoft::logo(36.))
            .child(
                div()
                    .mt(px(20.))
                    .font_family(horizon_theme::glass::DISPLAY_FONT)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(22.))
                    .line_height(px(27.5))
                    .text_color(white(ink::FULL))
                    .child(heading),
            )
            .child(
                ui::text(14., FontWeight::NORMAL, 0.65)
                    .mt(px(8.))
                    .line_height(px(21.7))
                    .child(note),
            )
            .children(button)
            .when(configured, |d| {
                d.child(
                    ui::text(12., FontWeight::NORMAL, 0.45)
                        .mt(px(12.))
                        .line_height(px(18.))
                        .child(tr(
                            "Microsoft's own page opens in your browser. Horizon never sees your \
                             password.",
                        )),
                )
            })
    }

    /// Local and third-party account providers. These profiles are intentionally separate from
    /// Microsoft's ownership flow: offline accounts need no network, while Ely.by uses its own
    /// OAuth credentials and session provider.
    pub(super) fn glass_alternate_accounts(&mut self, cx: &mut Context<Self>) -> Div {
        let t = self.theme;
        let focused = self.offline_account_focused;
        let field = div()
            .id("glass-offline-name")
            .track_focus(&self.offline_account_focus)
            .flex()
            .items_center()
            .h(px(42.))
            .flex_1()
            .min_w_0()
            .px(px(12.))
            .rounded(px(9.))
            .border_1()
            .border_color(if focused { t.accent } else { white(ui::edge::REST) })
            .bg(white(0.035))
            .font_family(horizon_theme::glass::FONT)
            .text_size(px(14.))
            .cursor_text()
            .child(line_edit::content(
                &self.offline_account_input,
                &t,
                focused,
                false,
                false,
                "Minecraft username",
            ))
            .on_click(cx.listener(|this, _: &ClickEvent, window, cx| {
                window.focus(&this.offline_account_focus, cx);
                cx.notify();
            }))
            .on_key_down(cx.listener(|this, ev: &KeyDownEvent, window, cx| {
                match line_edit::handle(&mut this.offline_account_input, ev, cx) {
                    line_edit::Key::Pass => return,
                    line_edit::Key::Escape => window.blur(cx),
                    line_edit::Key::Enter => {
                        let name = this.offline_account_input.text().trim().to_string();
                        match this.accounts.add_offline(&name).and_then(|a| {
                            this.accounts.save()?;
                            Ok(a)
                        }) {
                            Ok(_) => {
                                this.offline_account_input.set(String::new());
                                this.offline_account_error = None;
                            }
                            Err(e) => this.offline_account_error = Some(e),
                        }
                    }
                    line_edit::Key::Edited | line_edit::Key::Moved => {}
                    _ => {}
                }
                cx.stop_propagation();
                cx.notify();
            }));
        let field = line_edit::mouse(field, cx, |this| &mut this.offline_account_input);
        let add = button("glass-add-offline", "Add offline", Kind::Secondary, &t)
            .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                let name = this.offline_account_input.text().trim().to_string();
                match this.accounts.add_offline(&name).and_then(|a| {
                    this.accounts.save()?;
                    Ok(a)
                }) {
                    Ok(_) => {
                        this.offline_account_input.set(String::new());
                        this.offline_account_error = None;
                    }
                    Err(e) => this.offline_account_error = Some(e),
                }
                cx.notify();
            }));
        let mut card = div()
            .flex()
            .flex_col()
            .gap(px(12.))
            .rounded(px(16.))
            .bg(white(0.045))
            .border_1()
            .border_color(white(ui::edge::REST))
            .p(px(20.))
            .child(
                div()
                    .font_family(horizon_theme::glass::DISPLAY_FONT)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(px(18.))
                    .text_color(white(ink::FULL))
                    .child(tr("Other account types")),
            )
            .child(
                ui::text(13., FontWeight::NORMAL, 0.65)
                    .child(tr("Create a local offline profile, or sign in with an Ely.by account.")),
            )
            .child(div().flex().gap(px(8.)).child(field).child(add));
        if let Some(error) = self.offline_account_error.clone() {
            card = card.child(div().text_color(t.danger).text_size(px(12.)).child(error));
        }
        let ely_configured = account::ely::client_id().is_some();
        let ely_controls: AnyElement = if let Some(code) = self.ely_device_code.clone() {
            let uri = code.verification_url.clone();
            let user_code = code.user_code.clone();
            let cancel = button("glass-ely-cancel", "Cancel", Kind::Ghost, &t)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    if let Some(cancel) = &this.ely_cancel {
                        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    cx.notify();
                }));
            div()
                .flex()
                .flex_col()
                .gap(px(8.))
                .child(ui::text(13., FontWeight::MEDIUM, 0.8).child(tr("Open Ely.by and enter this code:")))
                .child(
                    div()
                        .font_family(theme::MONO)
                        .text_size(px(18.))
                        .text_color(white(ink::FULL))
                        .child(user_code.clone()),
                )
                .child(
                    div()
                        .flex()
                        .gap(px(6.))
                        .child(button("glass-ely-copy", "Copy code", Kind::Secondary, &t).on_click(move |_, _, cx| {
                            copy_to_clipboard(cx, gpui::ClipboardItem::new_string(user_code.clone()));
                        }))
                        .child(button("glass-ely-open", "Open Ely.by", Kind::Secondary, &t).on_click(move |_, _, cx| {
                            cx.open_url(&uri);
                        }))
                        .child(cancel),
                )
                .into_any_element()
        } else if self.ely_sign_in_busy {
            div()
                .flex()
                .items_center()
                .gap(px(8.))
                .child(ui::text(13., FontWeight::NORMAL, 0.65).child(tr("Waiting for Ely.by authorization…")))
                .child(button("glass-ely-cancel-wait", "Cancel", Kind::Ghost, &t).on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    if let Some(cancel) = &this.ely_cancel {
                        cancel.store(true, std::sync::atomic::Ordering::Relaxed);
                    }
                    cx.notify();
                })))
                .into_any_element()
        } else if ely_configured {
            button("glass-ely-sign-in", "Sign in with Ely.by", Kind::Secondary, &t)
                .on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                    let Some(client_id) = account::ely::client_id() else {
                        this.ely_sign_in_error = Some(account::ely::NOT_CONFIGURED.to_string());
                        cx.notify();
                        return;
                    };
                    let cancel = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
                    this.ely_cancel = Some(cancel.clone());
                    this.ely_sign_in_busy = true;
                    this.ely_device_code = None;
                    this.ely_sign_in_error = None;
                    let tx = this.tx.clone();
                    std::thread::spawn(move || {
                        let result = account::ely::sign_in(
                            &client_id,
                            &|code| { let _ = tx.send(Msg::ElyDeviceCode(code.clone())); },
                            &|| cancel.load(std::sync::atomic::Ordering::Relaxed),
                        );
                        let _ = tx.send(Msg::ElySignInDone(result));
                    });
                    cx.notify();
                }))
                .into_any_element()
        } else {
            ui::text(12., FontWeight::NORMAL, 0.55)
                .child(tr("Ely.by sign-in needs HORIZON_ELY_CLIENT_ID in this build."))
                .into_any_element()
        };
        card = card.child(ely_controls);
        if let Some(error) = self.ely_sign_in_error.clone() {
            card = card.child(div().text_color(t.danger).text_size(px(12.)).child(error));
        }
        card
    }

}
