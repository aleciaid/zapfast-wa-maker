//! Help Desk ticket dialogs, the mark under a message, and the Settings row.

use egui::{Align, CornerRadius, Frame, Layout, Margin, Sense, Stroke, vec2};

use crate::app::App;
use crate::archive::Ticket;
use crate::helpdesk::{Form, Priority, Status, UpdateForm};
use crate::i18n::{Locale, gettext};
use crate::model::Action;
use crate::theme::{self, Icon, Palette};

/// Draws whichever ticket dialog is open and answers a finished connection
/// check.
pub fn show(app: &mut App, ctx: &egui::Context) {
    poll_test(app);
    if ctx.input(|input| input.key_pressed(egui::Key::Escape))
        && (app.helpdesk_form.is_some()
            || app.helpdesk_detail.is_some()
            || app.helpdesk_update.is_some())
    {
        app.actions.push(Action::CloseTicketDialog);
        return;
    }
    if app.helpdesk_form.is_some() {
        create(app, ctx);
    }
    if app.helpdesk_detail.is_some() {
        detail(app, ctx);
    }
    if app.helpdesk_update.is_some() {
        update(app, ctx);
    }
}

fn poll_test(app: &mut App) {
    let Some(receiver) = app.helpdesk_test_rx.take() else {
        return;
    };
    match receiver.try_recv() {
        Ok(result) => {
            app.helpdesk_testing = false;
            app.helpdesk_test_result = Some(result.clone());
            match result {
                Ok(said) => app.toast(said),
                Err(error) => app.toast_error(error),
            }
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => {
            app.helpdesk_test_rx = Some(receiver);
        }
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            app.helpdesk_testing = false;
        }
    }
}

fn modal_frame(palette: &Palette) -> Frame {
    Frame::new()
        .fill(palette.overlay)
        .stroke(Stroke::new(1.0, palette.outline))
        .corner_radius(CornerRadius::same(theme::RADIUS + 4))
        .inner_margin(Margin::same(22))
        .shadow(palette.modal_shadow())
}

/// The create-ticket form.
fn create(app: &mut App, ctx: &egui::Context) {
    let palette = app.palette;
    let locale = app.locale;
    let width = (ctx.content_rect().width() - 48.0).clamp(180.0, 440.0);
    let Some(form) = app.helpdesk_form.as_mut() else {
        return;
    };
    let mut submit = false;
    let mut close = false;
    egui::Modal::new(egui::Id::unique("helpdesk-create"))
        .frame(modal_frame(&palette))
        .backdrop_color(palette.shadow)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 8.0;
            theme::text(
                ui,
                gettext(locale, "Create ticket"),
                theme::bold(18.0),
                palette.text,
            );
            theme::paragraph(
                ui,
                gettext(
                    locale,
                    "The ticket goes to your Help Desk. Its fields are what you type here; no chat history is uploaded.",
                ),
                theme::regular(12.5),
                palette.secondary,
            );
            text_field(ui, &palette, gettext(locale, "Subject").as_ref(), &mut form.subject, false);
            text_field(
                ui,
                &palette,
                gettext(locale, "Description").as_ref(),
                &mut form.description,
                true,
            );
            theme::text(
                ui,
                gettext(locale, "Priority"),
                theme::medium(12.0),
                palette.secondary,
            );
            ui.horizontal_wrapped(|ui| {
                for priority in Priority::ALL {
                    let icon = (form.priority == priority).then_some(Icon::Check);
                    if theme::soft_button(
                        ui,
                        &palette,
                        icon,
                        &priority_label(locale, priority),
                        false,
                    )
                    .clicked()
                    {
                        form.priority = priority;
                    }
                }
            });
            text_field(
                ui,
                &palette,
                gettext(locale, "Customer ID").as_ref(),
                &mut form.customer_id,
                false,
            );
            buttons(
                ui,
                &palette,
                locale,
                gettext(locale, "Create ticket").as_ref(),
                form.submitting,
                &mut submit,
                &mut close,
            );
        });
    if close {
        app.actions.push(Action::CloseTicketDialog);
    }
    if submit {
        app.actions.push(Action::SubmitTicket);
    }
}

/// One ticket's fields and its note history.
fn detail(app: &mut App, ctx: &egui::Context) {
    let palette = app.palette;
    let locale = app.locale;
    let width = (ctx.content_rect().width() - 48.0).clamp(180.0, 460.0);
    let Some(ticket) = app.helpdesk_detail.clone() else {
        return;
    };
    let mut update = false;
    let mut close = false;
    egui::Modal::new(egui::Id::unique("helpdesk-detail"))
        .frame(modal_frame(&palette))
        .backdrop_color(palette.shadow)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 7.0;
            theme::text(
                ui,
                format!("{} #{}", gettext(locale, "Ticket"), ticket.ticket_id),
                theme::bold(18.0),
                palette.text,
            );
            badge(ui, &palette, locale, &ticket.status);
            ticket_line(
                ui,
                &palette,
                gettext(locale, "Subject").as_ref(),
                &ticket.subject,
            );
            ticket_line(
                ui,
                &palette,
                gettext(locale, "Priority").as_ref(),
                &priority_label_text(locale, &ticket.priority),
            );
            ticket_line(
                ui,
                &palette,
                gettext(locale, "Customer ID").as_ref(),
                &ticket
                    .customer_id
                    .map_or_else(|| "—".to_owned(), |id| id.to_string()),
            );
            ticket_line(
                ui,
                &palette,
                gettext(locale, "Created").as_ref(),
                ticket.created_at.as_deref().unwrap_or("—"),
            );
            ticket_line(
                ui,
                &palette,
                gettext(locale, "Updated").as_ref(),
                ticket.updated_at.as_deref().unwrap_or("—"),
            );
            if !ticket.description.trim().is_empty() {
                theme::text(
                    ui,
                    gettext(locale, "Description"),
                    theme::medium(12.0),
                    palette.secondary,
                );
                theme::paragraph(
                    ui,
                    ticket.description.as_str(),
                    theme::regular(13.0),
                    palette.text,
                );
            }
            if !ticket.history.is_empty() {
                theme::text(
                    ui,
                    gettext(locale, "Notes"),
                    theme::medium(12.0),
                    palette.secondary,
                );
                for note in &ticket.history {
                    let at = note.at.as_deref().unwrap_or("");
                    theme::text(
                        ui,
                        format!("{} · {at}", status_label(locale, &note.status)),
                        theme::medium(12.0),
                        palette.text,
                    );
                    if !note.notes.trim().is_empty() {
                        theme::paragraph(
                            ui,
                            note.notes.as_str(),
                            theme::regular(12.5),
                            palette.secondary,
                        );
                    }
                }
            }
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::soft_button(
                        ui,
                        &palette,
                        None,
                        gettext(locale, "Close").as_ref(),
                        false,
                    )
                    .clicked()
                    {
                        close = true;
                    }
                    if theme::soft_button(
                        ui,
                        &palette,
                        Some(Icon::Pencil),
                        gettext(locale, "Update status").as_ref(),
                        false,
                    )
                    .clicked()
                    {
                        update = true;
                    }
                });
            });
        });
    if close {
        app.actions.push(Action::CloseTicketDialog);
    }
    if update {
        app.helpdesk_update = Some(UpdateForm {
            chat: ticket.chat.clone(),
            ticket_id: ticket.ticket_id.clone(),
            status: Status::parse(&ticket.status).unwrap_or_default(),
            notes: String::new(),
            submitting: false,
        });
        app.helpdesk_detail = None;
    }
}

/// The status-change form.
fn update(app: &mut App, ctx: &egui::Context) {
    let palette = app.palette;
    let locale = app.locale;
    let width = (ctx.content_rect().width() - 48.0).clamp(180.0, 440.0);
    let Some(form) = app.helpdesk_update.as_mut() else {
        return;
    };
    let mut submit = false;
    let mut close = false;
    egui::Modal::new(egui::Id::unique("helpdesk-update"))
        .frame(modal_frame(&palette))
        .backdrop_color(palette.shadow)
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 8.0;
            theme::text(
                ui,
                format!("{} #{}", gettext(locale, "Update ticket"), form.ticket_id),
                theme::bold(18.0),
                palette.text,
            );
            theme::text(
                ui,
                gettext(locale, "New status"),
                theme::medium(12.0),
                palette.secondary,
            );
            ui.horizontal_wrapped(|ui| {
                for status in Status::ALL {
                    let icon = (form.status == status).then_some(Icon::Check);
                    if theme::soft_button(
                        ui,
                        &palette,
                        icon,
                        &status_label(locale, status.as_str()),
                        false,
                    )
                    .clicked()
                    {
                        form.status = status;
                    }
                }
            });
            text_field(
                ui,
                &palette,
                gettext(locale, "Notes").as_ref(),
                &mut form.notes,
                true,
            );
            buttons(
                ui,
                &palette,
                locale,
                gettext(locale, "Update status").as_ref(),
                form.submitting,
                &mut submit,
                &mut close,
            );
        });
    if close {
        app.actions.push(Action::CloseTicketDialog);
    }
    if submit {
        app.actions.push(Action::SubmitTicketStatus);
    }
}

fn buttons(
    ui: &mut egui::Ui,
    palette: &Palette,
    locale: Locale,
    submit_label: &str,
    submitting: bool,
    submit: &mut bool,
    close: &mut bool,
) {
    ui.add_space(4.0);
    ui.horizontal(|ui| {
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            if theme::soft_button(ui, palette, None, gettext(locale, "Close").as_ref(), false)
                .clicked()
            {
                *close = true;
            }
            if !submitting
                && theme::soft_button(ui, palette, Some(Icon::Check), submit_label, false).clicked()
            {
                *submit = true;
            }
        });
    });
    if submitting {
        theme::paragraph(
            ui,
            gettext(locale, "Talking to the Help Desk…"),
            theme::regular(12.0),
            palette.secondary,
        );
    }
}

fn text_field(
    ui: &mut egui::Ui,
    palette: &Palette,
    label: &str,
    value: &mut String,
    multiline: bool,
) {
    theme::text(ui, label, theme::medium(12.0), palette.secondary);
    let edit = if multiline {
        egui::TextEdit::multiline(value).desired_rows(4)
    } else {
        egui::TextEdit::singleline(value)
    };
    ui.add(
        edit.font(theme::regular(13.5))
            .text_color(palette.text)
            .desired_width(f32::INFINITY),
    );
}

fn ticket_line(ui: &mut egui::Ui, palette: &Palette, label: &str, value: &str) {
    ui.horizontal_wrapped(|ui| {
        theme::text(ui, label, theme::medium(12.0), palette.secondary);
        theme::text(ui, value, theme::regular(13.0), palette.text);
    });
}

/// The ticket mark under the message it was opened from.
pub fn bubble_indicator(
    ui: &mut egui::Ui,
    palette: &Palette,
    locale: Locale,
    ticket: &Ticket,
    actions: &mut Vec<Action>,
) {
    let color = status_color(palette, &ticket.status);
    let label = gettext(locale, "Ticket #{id} · {status}")
        .replace("{id}", &ticket.ticket_id)
        .replace("{status}", &status_label(locale, &ticket.status));
    let galley = ui
        .painter()
        .layout_no_wrap(label.clone(), theme::medium(11.0), color);
    let size = galley.size() + vec2(16.0, 8.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::from(rect.height() / 2.0);
        ui.painter().rect_filled(rect, radius, palette.overlay);
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, color),
            egui::StrokeKind::Inside,
        );
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, color);
    }
    let response = response
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text(gettext(locale, "View ticket"));
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), &label));
    if response.clicked() {
        actions.push(Action::ViewTicket {
            chat: ticket.chat.clone(),
            ticket_id: ticket.ticket_id.clone(),
        });
    }
}

/// Settings > Tools > Help Desk Ticketing.
pub fn settings(ui: &mut egui::Ui, app: &mut App) {
    let palette = app.palette;
    let locale = app.locale;
    ui.add_space(4.0);
    let configured = app.helpdesk_token.is_some();
    theme::paragraph(
        ui,
        if configured {
            gettext(locale, "A token is saved in the OS keychain.")
        } else {
            gettext(
                locale,
                "Not configured. Save an API token to turn ticketing on.",
            )
        },
        theme::regular(12.5),
        palette.secondary,
    );
    if let Some(error) = &app.helpdesk_token_error {
        theme::paragraph(ui, error.as_str(), theme::regular(12.0), palette.danger);
    }
    ui.add_space(6.0);
    theme::text(
        ui,
        gettext(locale, "API Base URL"),
        theme::medium(12.0),
        palette.secondary,
    );
    let response = ui.add(
        egui::TextEdit::singleline(&mut app.settings.helpdesk_base_url)
            .font(theme::regular(13.0))
            .text_color(palette.text)
            .desired_width(f32::INFINITY),
    );
    if response.changed() {
        app.actions.push(Action::SettingsChanged);
    }
    theme::text(
        ui,
        gettext(locale, "API Token"),
        theme::medium(12.0),
        palette.secondary,
    );
    let hint = if configured {
        gettext(
            locale,
            "Saved in the keychain. Type a new token to replace it.",
        )
    } else {
        gettext(locale, "Paste the token from your Help Desk.")
    };
    ui.add(
        egui::TextEdit::singleline(&mut app.helpdesk_token_input)
            .hint_text(hint.as_ref())
            .password(true)
            .font(theme::regular(13.0))
            .text_color(palette.text)
            .desired_width(f32::INFINITY),
    );
    ui.add_space(6.0);
    ui.horizontal_wrapped(|ui| {
        if theme::soft_button(
            ui,
            &palette,
            Some(Icon::Check),
            gettext(locale, "Save configuration").as_ref(),
            false,
        )
        .clicked()
        {
            app.actions.push(Action::SaveHelpDesk);
        }
        ui.add_enabled_ui(!app.helpdesk_testing && configured, |ui| {
            let label = if app.helpdesk_testing {
                gettext(locale, "Testing…")
            } else {
                gettext(locale, "Test connection")
            };
            if theme::soft_button(
                ui,
                &palette,
                Some(Icon::ExternalLink),
                label.as_ref(),
                false,
            )
            .clicked()
            {
                app.actions.push(Action::TestHelpDesk);
            }
        });
        if configured
            && theme::soft_button(
                ui,
                &palette,
                None,
                gettext(locale, "Remove token").as_ref(),
                true,
            )
            .clicked()
        {
            app.actions.push(Action::ForgetHelpDesk);
        }
    });
    if let Some(result) = &app.helpdesk_test_result {
        ui.add_space(4.0);
        match result {
            Ok(said) => {
                theme::paragraph(ui, said.as_str(), theme::regular(12.0), palette.secondary);
            }
            Err(error) => {
                theme::paragraph(ui, error.as_str(), theme::regular(12.0), palette.danger);
            }
        }
    }
}

fn badge(ui: &mut egui::Ui, palette: &Palette, locale: Locale, status: &str) {
    let color = status_color(palette, status);
    let label = status_label(locale, status);
    let galley = ui
        .painter()
        .layout_no_wrap(label, theme::medium(11.0), color);
    let (rect, _) = ui.allocate_exact_size(galley.size() + vec2(14.0, 6.0), Sense::hover());
    if ui.is_rect_visible(rect) {
        let radius = CornerRadius::from(rect.height() / 2.0);
        ui.painter().rect_stroke(
            rect,
            radius,
            Stroke::new(1.0, color),
            egui::StrokeKind::Inside,
        );
        ui.painter()
            .galley(rect.center() - galley.size() / 2.0, galley, color);
    }
}

fn status_color(palette: &Palette, status: &str) -> egui::Color32 {
    match Status::parse(status) {
        Some(Status::Open) => palette.link,
        Some(Status::InProgress) => palette.warning,
        Some(Status::Pending) => theme::blend(palette.warning, palette.text, 0.25),
        Some(Status::Resolved) => palette.accent,
        Some(Status::Closed) | None => palette.secondary,
    }
}

fn status_label(locale: Locale, status: &str) -> String {
    match Status::parse(status) {
        Some(Status::Open) => gettext(locale, "Open").into_owned(),
        Some(Status::InProgress) => gettext(locale, "In progress").into_owned(),
        Some(Status::Pending) => gettext(locale, "Pending").into_owned(),
        Some(Status::Resolved) => gettext(locale, "Resolved").into_owned(),
        Some(Status::Closed) => gettext(locale, "Closed").into_owned(),
        None => status.to_ascii_uppercase(),
    }
}

fn priority_label(locale: Locale, priority: Priority) -> String {
    match priority {
        Priority::Low => gettext(locale, "Low").into_owned(),
        Priority::Medium => gettext(locale, "Medium").into_owned(),
        Priority::High => gettext(locale, "High").into_owned(),
        Priority::Urgent => gettext(locale, "Urgent").into_owned(),
    }
}

fn priority_label_text(locale: Locale, priority: &str) -> String {
    match Priority::parse(priority) {
        Some(priority) => priority_label(locale, priority),
        None => priority.to_ascii_uppercase(),
    }
}

/// The ticket form for a message whose text seeds the subject and description.
pub fn new_form(chat: &str, message: &str, text: &str, customer_id: Option<i64>) -> Form {
    crate::helpdesk::form_for(chat, message, text, customer_id)
}
