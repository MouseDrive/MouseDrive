#![deny(unsafe_code)]

use std::collections::VecDeque;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{Button, ComboBox, Context, Id, Modal, RichText, ScrollArea, TextEdit, Ui};
use mousedrive::config::Tuning;
use mousedrive::control::{AbSide, Command, Shared, Snapshot};
use mousedrive::disk::{DiskWriter, JobState, Pending};
use mousedrive::log;
use mousedrive::platform;
use mousedrive::profiles::{
    LoadedProfile, MAX_NAME_LEN, NameError, ProfileError, ProfileStore, validate_name,
};
use mousedrive::session::Session;

use super::dialog::{self, Buttons, Choice, Focus};
use super::icons::{self, Icon};
use super::notices::{Level, Notice, Notices};
use super::startup::{backup_result_notice_for, profile_corrected_notice};
use super::theme;
use super::widgets::Cx;
use crate::lang::{Strings, fill};

const DIALOG_WIDTH: f32 = 340.0;
#[cfg(windows)]
const FILE_MANAGER: &str = "explorer";
#[cfg(target_os = "linux")]
const FILE_MANAGER: &str = "xdg-open";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NameAction {
    SaveAs,
    Duplicate,
    Rename,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Dialog {
    Name(NameAction),
    Switch(String),
    Delete,
    Import,
}

pub struct Env<'a> {
    pub session: &'a mut Session,
    pub shared: &'a Shared,
    pub snap: &'a Snapshot,
    pub notices: &'a mut Notices,
}

type ProfileResult<T> = Result<T, ProfileError>;
type LoadResult = (ProfileResult<LoadedProfile>, Option<ProfileResult<PathBuf>>);

struct Saving {
    name: String,
    tuning: Tuning,
    pending: Pending<ProfileResult<()>>,
}

pub struct ProfilesUi {
    store: Option<ProfileStore>,
    disk: Arc<DiskWriter>,
    names: Vec<String>,
    dialog: Option<Dialog>,
    input: String,
    import_error: Option<String>,
    focus_input: bool,
    saving: VecDeque<Saving>,
}

fn lost_job() -> ProfileError {
    ProfileError::Io(io::Error::from(io::ErrorKind::Interrupted))
}

impl ProfilesUi {
    pub fn new(
        store: Option<ProfileStore>,
        disk: Arc<DiskWriter>,
        s: &Strings,
        notices: &mut Notices,
    ) -> Self {
        let mut profiles = Self {
            store,
            disk,
            names: Vec::new(),
            dialog: None,
            input: String::new(),
            import_error: None,
            focus_input: false,
            saving: VecDeque::new(),
        };
        profiles.refresh(s, notices);
        profiles
    }

    fn run_on_disk<T, F>(&self, job: F) -> ProfileResult<T>
    where
        T: Send + 'static,
        F: FnOnce() -> ProfileResult<T> + Send + 'static,
    {
        self.disk.run(job).unwrap_or_else(|| Err(lost_job()))
    }

    pub fn is_saving(&self) -> bool {
        !self.saving.is_empty()
    }

    fn saving_current(&self, session: &Session) -> bool {
        let cfg = session.config();
        self.saving
            .back()
            .is_some_and(|last| last.name == cfg.active_profile && last.tuning == cfg.tuning)
    }

    pub fn refresh(&mut self, s: &Strings, notices: &mut Notices) {
        let Some(store) = &self.store else {
            return;
        };
        match store.list() {
            Ok(names) => self.names = names,
            Err(e) => notices.error(fill(
                s.err_profile_list,
                &[("error", &profile_error_text(&e, s))],
            )),
        }
    }

    pub fn bar(&mut self, ui: &mut Ui, cx: &Cx, env: &mut Env) {
        if self.store.is_none() {
            return;
        }
        self.combo(ui, cx, env);
        let saving = self.saving_current(env.session);
        let dirty = env.session.is_dirty() && !saving;
        if ui
            .add_enabled(
                dirty,
                Button::new(theme::bold(cx.s.btn_save).color(theme::TEXT)).fill(if dirty {
                    theme::PRIMARY
                } else {
                    theme::ELEVATED
                }),
            )
            .on_hover_text(cx.s.save_hint)
            .clicked()
        {
            self.save_active(cx.s, env.session, env.notices);
        }
        let state = if saving {
            cx.s.saving
        } else if dirty {
            cx.s.profile_unsaved
        } else {
            cx.s.profile_saved
        };
        ui.label(RichText::new(state).small().color(if dirty {
            ui.visuals().warn_fg_color
        } else {
            theme::MUTED
        }))
        .on_hover_text(if saving || dirty {
            cx.s.tip_unsaved
        } else {
            cx.s.profile_saved
        });
        self.menu(ui, cx, env);
        history_buttons(ui, cx, env.session);
        let compare_label = match env.snap.ab_side {
            Some(AbSide::A) => "A/B: A",
            Some(AbSide::B) => "A/B: B",
            None => "A/B",
        };
        ui.menu_button(compare_label, |ui| ab_controls(ui, cx, env));
        if env.snap.pending_apply {
            ui.spinner();
            ui.label(RichText::new(cx.s.pending_apply).weak());
        }
    }

    fn combo(&mut self, ui: &mut Ui, cx: &Cx, env: &mut Env) {
        let active = env.session.config().active_profile.clone();
        let mut chosen = None;
        let label = ui.label(cx.s.profile);
        ui.add_enabled_ui(env.snap.ab_side.is_none(), |ui| {
            ComboBox::from_id_salt("profile_combo")
                .selected_text(&active)
                .show_ui(ui, |ui| {
                    for name in &self.names {
                        if ui.selectable_label(*name == active, name).clicked() {
                            chosen = Some(name.clone());
                        }
                    }
                })
                .response
                .labelled_by(label.id);
        });
        if let Some(name) = chosen {
            self.request_switch(name, cx.s, env);
        }
    }

    fn menu(&mut self, ui: &mut Ui, cx: &Cx, env: &mut Env) {
        let s = cx.s;
        let active = env.session.config().active_profile.clone();
        ui.menu_button(cx.s.profile_actions, |ui| {
            let actions = [
                (s.btn_save_as, NameAction::SaveAs),
                (s.btn_duplicate, NameAction::Duplicate),
                (s.btn_rename, NameAction::Rename),
            ];
            for (label, action) in actions {
                if ui.button(label).clicked() {
                    self.open_name_dialog(action, &active);
                    ui.close();
                }
            }
            if ui
                .add_enabled(self.names.len() > 1, Button::new(s.btn_delete))
                .clicked()
            {
                self.dialog = Some(Dialog::Delete);
                ui.close();
            }
            ui.separator();
            let revert = ui.add_enabled(env.session.is_dirty(), Button::new(s.btn_revert));
            if revert.on_hover_text(s.tip_revert).clicked() {
                env.session.revert_to_saved();
                ui.close();
            }
            ui.separator();
            if ui.button(s.btn_copy_profile).clicked() {
                match env.session.config().tuning.to_toml() {
                    Ok(toml) => {
                        ui.ctx().copy_text(toml);
                        env.notices
                            .push(Notice::new(Level::Info, s.notice_profile_copied));
                    }
                    Err(e) => env.notices.error(s.config_error(&e)),
                }
                ui.close();
            }
            if ui.button(s.btn_import_profile).clicked() {
                self.input.clear();
                self.import_error = None;
                self.focus_input = true;
                self.dialog = Some(Dialog::Import);
                ui.close();
            }
            if ui.button(s.btn_open_folder).clicked() {
                self.open_folder(s, env.notices);
                ui.close();
            }
        });
    }

    fn open_name_dialog(&mut self, action: NameAction, active: &str) {
        self.input = match action {
            NameAction::SaveAs => String::new(),
            NameAction::Duplicate => unique_copy_name(active, &self.names),
            NameAction::Rename => active.to_string(),
        };
        self.focus_input = true;
        self.dialog = Some(Dialog::Name(action));
    }

    fn open_folder(&self, s: &Strings, notices: &mut Notices) {
        let Some(store) = &self.store else {
            return;
        };
        let result =
            std::fs::create_dir_all(store.dir()).and_then(|()| open_in_file_manager(store.dir()));
        if let Err(e) = result {
            notices.error(fill(s.err_launch, &[("error", &s.io_error(&e))]));
        }
    }

    pub fn save_active(&mut self, s: &Strings, session: &Session, notices: &mut Notices) -> bool {
        let Some(store) = self.store.clone() else {
            notices.error(s.err_no_config_dir);
            return false;
        };
        if self.saving_current(session) {
            return true;
        }
        let name = session.config().active_profile.clone();
        let tuning = session.config().tuning.clone();
        let (job_name, job_tuning) = (name.clone(), tuning.clone());
        let pending = self.disk.submit(move || {
            let result = store.save(&job_name, &job_tuning);
            if let Err(e) = &result {
                log::error(&format!("profil kaydedilemedi ({job_name}): {e}"));
            }
            result
        });
        self.saving.push_back(Saving {
            name,
            tuning,
            pending,
        });
        true
    }

    pub fn save_active_now(
        &mut self,
        s: &Strings,
        session: &mut Session,
        notices: &mut Notices,
    ) -> bool {
        self.save_active(s, session, notices) && self.settle(s, session, notices)
    }

    pub fn poll(&mut self, s: &Strings, session: &mut Session, notices: &mut Notices) {
        while let Some(first) = self.saving.front() {
            let result = match first.pending.state() {
                JobState::Running => return,
                JobState::Done(result) => result,
                JobState::Lost => Err(lost_job()),
            };
            if let Some(done) = self.saving.pop_front() {
                self.saved((done.name, done.tuning), result, s, session, notices);
            }
        }
    }

    pub fn settle(&mut self, s: &Strings, session: &mut Session, notices: &mut Notices) -> bool {
        let mut all_ok = true;
        while let Some(done) = self.saving.pop_front() {
            let Saving {
                name,
                tuning,
                pending,
            } = done;
            let result = pending.wait().unwrap_or_else(|| Err(lost_job()));
            all_ok &= result.is_ok();
            self.saved((name, tuning), result, s, session, notices);
        }
        all_ok
    }

    fn saved(
        &mut self,
        (name, tuning): (String, Tuning),
        result: ProfileResult<()>,
        s: &Strings,
        session: &mut Session,
        notices: &mut Notices,
    ) {
        match result {
            Ok(()) => {
                if session.config().active_profile == name {
                    session.mark_saved_as(tuning);
                }
                self.refresh(s, notices);
            }
            Err(e) => notices.error(fill(
                s.err_profile_save,
                &[("error", &profile_error_text(&e, s))],
            )),
        }
    }

    fn request_switch(&mut self, name: String, s: &Strings, env: &mut Env) {
        if name == env.session.config().active_profile {
            return;
        }
        self.settle(s, env.session, env.notices);
        if env.session.is_dirty() {
            self.dialog = Some(Dialog::Switch(name));
        } else {
            self.switch_to(&name, s, env);
        }
    }

    fn load(&mut self, name: &str, s: &Strings, env: &mut Env) -> Option<LoadResult> {
        let store = self.store.clone()?;
        self.settle(s, env.session, env.notices);
        let interval = f64::from(env.session.config().thread_interval_ms);
        let wanted = name.to_string();
        let result = self.disk.run(move || {
            let loaded = store.load(&wanted, interval);
            let backup = loaded.is_err().then(|| store.backup(&wanted));
            (loaded, backup)
        });
        Some(result.unwrap_or_else(|| (Err(lost_job()), None)))
    }

    fn switch_to(&mut self, name: &str, s: &Strings, env: &mut Env) -> bool {
        let Some((loaded, backup)) = self.load(name, s, env) else {
            return false;
        };
        match loaded {
            Ok(loaded) => {
                if !loaded.corrected.is_empty() {
                    env.notices
                        .push(profile_corrected_notice(s, name, &loaded.corrected));
                }
                let tuning = Box::new(loaded.tuning);
                env.shared.send(Command::ApplyProfile {
                    name: name.to_string(),
                    tuning,
                });
                true
            }
            Err(e) => {
                for notice in load_failed_notices(&e, backup, s) {
                    env.notices.push(notice);
                }
                false
            }
        }
    }

    pub fn dialogs(&mut self, ctx: &Context, cx: &Cx, env: &mut Env) {
        let Some(dialog) = self.dialog.clone() else {
            return;
        };
        let done = match dialog {
            Dialog::Name(action) => self.name_dialog(ctx, cx, env, action),
            Dialog::Switch(name) => self.switch_dialog(ctx, cx, env, &name),
            Dialog::Delete => self.delete_dialog(ctx, cx, env),
            Dialog::Import => self.import_dialog(ctx, cx, env),
        };
        if done {
            self.dialog = None;
        }
    }

    fn name_dialog(&mut self, ctx: &Context, cx: &Cx, env: &mut Env, action: NameAction) -> bool {
        let s = cx.s;
        let active = env.session.config().active_profile.clone();
        let keep = (action == NameAction::Rename).then_some(active.as_str());
        let error = input_error(&self.input, &self.names, keep, s);
        let title = match action {
            NameAction::SaveAs => s.dlg_new_name,
            NameAction::Duplicate => s.dlg_duplicate,
            NameAction::Rename => s.dlg_rename,
        };
        let mut choice = None;
        let response = Modal::new(Id::unique("profile_name_dialog")).show(ctx, |ui| {
            ui.set_width(DIALOG_WIDTH);
            let label = ui.label(theme::bold(title));
            let edit = ui
                .add(TextEdit::singleline(&mut self.input).char_limit(MAX_NAME_LEN))
                .labelled_by(label.id);
            if std::mem::take(&mut self.focus_input) {
                edit.request_focus();
            }
            if let Some(e) = error.as_ref().filter(|_| !self.input.is_empty()) {
                ui.label(RichText::new(e).color(ui.visuals().error_fg_color));
            }
            let buttons = Buttons::confirm(s.btn_ok, s.btn_cancel)
                .enabled(error.is_none())
                .focus(Focus::Keep);
            choice = dialog::buttons(ui, &buttons);
        });
        match dialog::resolve(choice, response.should_close()) {
            None => false,
            Some(Choice::Primary) => {
                let name = self.input.clone();
                self.run_name_action(action, &name, s, env)
            }
            Some(_) => true,
        }
    }

    fn run_name_action(
        &mut self,
        action: NameAction,
        name: &str,
        s: &Strings,
        env: &mut Env,
    ) -> bool {
        let Some(store) = self.store.clone() else {
            return true;
        };
        let active = env.session.config().active_profile.clone();
        if action == NameAction::Rename && name == active {
            return true;
        }
        self.settle(s, env.session, env.notices);
        let (wanted, tuning) = (name.to_string(), env.session.config().tuning.clone());
        let result = self.run_on_disk(move || match action {
            NameAction::SaveAs => store.save_new(&wanted, &tuning),
            NameAction::Duplicate => store.duplicate(&active, &wanted),
            NameAction::Rename => store.rename(&active, &wanted),
        });
        if let Err(e) = result {
            env.notices.error(fill(
                s.err_profile_save,
                &[("error", &profile_error_text(&e, s))],
            ));
            return false;
        }
        if action != NameAction::Duplicate {
            env.session.config_mut().active_profile = name.to_string();
        }
        if action == NameAction::SaveAs {
            env.session.mark_saved();
        }
        self.refresh(s, env.notices);
        true
    }

    fn switch_dialog(&mut self, ctx: &Context, cx: &Cx, env: &mut Env, name: &str) -> bool {
        let s = cx.s;
        let active = env.session.config().active_profile.clone();
        let mut choice = None;
        let response = Modal::new(Id::unique("profile_switch_dialog")).show(ctx, |ui| {
            ui.set_width(DIALOG_WIDTH);
            ui.label(fill(s.switch_unsaved, &[("name", &active)]));
            ui.add_space(6.0);
            let buttons = Buttons::confirm(s.btn_save, s.btn_cancel).secondary(s.btn_dont_save);
            choice = dialog::buttons(ui, &buttons);
        });
        match dialog::resolve(choice, response.should_close()) {
            None => false,
            Some(Choice::Primary) => {
                if self.save_active_now(s, env.session, env.notices) {
                    self.switch_to(name, s, env);
                }
                true
            }
            Some(Choice::Secondary) => {
                self.switch_to(name, s, env);
                true
            }
            Some(Choice::Cancel) => true,
        }
    }

    fn delete_dialog(&mut self, ctx: &Context, cx: &Cx, env: &mut Env) -> bool {
        let s = cx.s;
        let active = env.session.config().active_profile.clone();
        let mut choice = None;
        let response = Modal::new(Id::unique("profile_delete_dialog")).show(ctx, |ui| {
            ui.set_width(DIALOG_WIDTH);
            ui.label(fill(s.delete_confirm, &[("name", &active)]));
            ui.add_space(6.0);
            choice = dialog::buttons(
                ui,
                &Buttons::destructive(s.btn_delete_confirm, s.btn_cancel),
            );
        });
        let choice = dialog::resolve(choice, response.should_close());
        if choice == Some(Choice::Primary) {
            self.delete_active(&active, s, env);
        }
        choice.is_some()
    }

    fn import_dialog(&mut self, ctx: &Context, cx: &Cx, env: &mut Env) -> bool {
        let s = cx.s;
        let mut choice = None;
        let response = Modal::new(Id::unique("profile_import_dialog")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.label(RichText::new(s.dlg_import_title).strong());
            super::theme::hint(ui, s.dlg_import_hint);
            ui.add_space(4.0);
            ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                let edit = ui.add(
                    TextEdit::multiline(&mut self.input)
                        .desired_rows(10)
                        .desired_width(f32::INFINITY)
                        .code_editor(),
                );
                if std::mem::take(&mut self.focus_input) {
                    edit.request_focus();
                }
            });
            if let Some(err) = &self.import_error {
                ui.label(RichText::new(err).color(ui.visuals().error_fg_color));
            }
            ui.add_space(4.0);
            let buttons = Buttons::confirm(s.btn_apply, s.btn_cancel)
                .enabled(!self.input.trim().is_empty())
                .focus(Focus::Keep)
                .without_enter();
            choice = dialog::buttons(ui, &buttons);
        });
        match dialog::resolve(choice, response.should_close()) {
            None => false,
            Some(Choice::Primary) => {
                let interval = f64::from(env.session.config().thread_interval_ms.max(1));
                match Tuning::from_toml_str(&self.input, interval) {
                    Ok(mut tuning) => {
                        let corrected = tuning.validate();
                        if !corrected.is_empty() {
                            let active = env.session.config().active_profile.clone();
                            env.notices
                                .push(profile_corrected_notice(s, &active, &corrected));
                        }
                        env.session.config_mut().tuning = tuning;
                        env.notices
                            .push(Notice::new(Level::Info, s.notice_profile_imported));
                        true
                    }
                    Err(e) => {
                        self.import_error = Some(fill(
                            s.err_profile_import,
                            &[("error", &s.config_error(&e))],
                        ));
                        false
                    }
                }
            }
            Some(_) => true,
        }
    }

    fn delete_active(&mut self, active: &str, s: &Strings, env: &mut Env) {
        let Some(next) = next_profile(&self.names, active) else {
            return;
        };
        if !self.switch_to(&next, s, env) {
            return;
        }
        let Some(store) = self.store.clone() else {
            return;
        };
        let name = active.to_string();
        match self.run_on_disk(move || store.delete(&name)) {
            Ok(()) => self.refresh(s, env.notices),
            Err(e) => {
                env.notices.error(fill(
                    s.err_profile_delete,
                    &[("error", &profile_error_text(&e, s))],
                ));
            }
        }
    }
}

pub fn open_in_file_manager(dir: &Path) -> io::Result<u32> {
    platform::spawn_reaped(platform::child_command(FILE_MANAGER).arg(dir))
}

fn history_buttons(ui: &mut Ui, cx: &Cx, session: &mut Session) {
    let (can_undo, can_redo) = (session.can_undo(), session.can_redo());
    if icons::button(ui, Icon::Undo, cx.s.btn_undo, can_undo, false).clicked() {
        session.undo();
    }
    if icons::button(ui, Icon::Redo, cx.s.btn_redo, can_redo, false).clicked() {
        session.redo();
    }
}

fn ab_controls(ui: &mut Ui, cx: &Cx, env: &mut Env) {
    let s = cx.s;
    let Some(side) = env.snap.ab_side else {
        if ui
            .button(s.ab_start)
            .on_hover_text(s.tip_ab_start)
            .clicked()
        {
            env.shared.send(Command::StartAb);
        }
        return;
    };
    let label = match side {
        AbSide::A => "A/B: A",
        AbSide::B => "A/B: B",
    };
    if ui
        .selectable_label(true, label)
        .on_hover_text(s.tip_ab_toggle)
        .clicked()
    {
        env.shared.send(Command::ToggleAb);
    }
    if ui.button(s.ab_end).on_hover_text(s.tip_ab_end).clicked() {
        env.shared.send(Command::EndAb);
    }
}

pub fn name_error_text(e: &NameError, s: &Strings) -> String {
    match e {
        NameError::Empty => s.name_empty.to_string(),
        NameError::TooLong => s.name_too_long.to_string(),
        NameError::InvalidChar(c) => {
            let shown = if c.is_control() {
                format!("U+{:04X}", u32::from(*c))
            } else {
                c.to_string()
            };
            fill(s.name_invalid_char, &[("c", &shown)])
        }
        NameError::TrailingDotOrSpace => s.name_trailing.to_string(),
        NameError::Reserved => s.name_reserved.to_string(),
        NameError::Duplicate => s.name_duplicate.to_string(),
    }
}

fn load_failed_notices(
    e: &ProfileError,
    backup: Option<ProfileResult<PathBuf>>,
    s: &Strings,
) -> Vec<Notice> {
    let text = fill(s.err_profile_load, &[("error", &profile_error_text(e, s))]);
    std::iter::once(Notice::new(Level::Error, text))
        .chain(backup.and_then(|b| backup_result_notice_for(b, s)))
        .collect()
}

pub fn profile_error_text(e: &ProfileError, s: &Strings) -> String {
    match e {
        ProfileError::Name(n) => name_error_text(n, s),
        ProfileError::Ambiguous { name, matches } => fill(
            s.profile_ambiguous,
            &[("name", name), ("names", &matches.join(", "))],
        ),
        ProfileError::NotFound(name) => fill(s.profile_not_found, &[("name", name)]),
        ProfileError::LastProfile => s.profile_last.to_string(),
        ProfileError::Io(e) => s.io_error(e),
        ProfileError::Config(e) => s.config_error(e),
    }
}

pub fn input_error(
    input: &str,
    names: &[String],
    keep: Option<&str>,
    s: &Strings,
) -> Option<String> {
    if let Err(e) = validate_name(input) {
        return Some(name_error_text(&e, s));
    }
    let wanted = input.to_lowercase();
    let taken = names
        .iter()
        .any(|n| Some(n.as_str()) != keep && n.to_lowercase() == wanted);
    taken.then(|| name_error_text(&NameError::Duplicate, s))
}

pub fn next_profile(names: &[String], active: &str) -> Option<String> {
    let i = names.iter().position(|n| n == active)?;
    names
        .get(i + 1)
        .or_else(|| i.checked_sub(1).and_then(|j| names.get(j)))
        .cloned()
}

pub fn unique_copy_name(base: &str, names: &[String]) -> String {
    let taken = |candidate: &str| {
        let wanted = candidate.to_lowercase();
        names.iter().any(|n| n.to_lowercase() == wanted)
    };
    (2..=names.len() + 2)
        .map(|i| format!("{base} ({i})"))
        .find(|c| !taken(c))
        .unwrap_or_else(|| format!("{base} (copy)"))
}
