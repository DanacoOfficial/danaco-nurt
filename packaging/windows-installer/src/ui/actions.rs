// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/actions.rs
// Responsibility:   Actions of the wizard: the buttons of the footer of each screen, the presses, the dialogs and the exit.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Actions of the wizard.

use std::sync::atomic::Ordering;
use std::time::Instant;

use eframe::egui::{self, ViewportCommand};

use super::{App, EXIT_CODE, Flow, Maintenance, RunMode, Screen};
use crate::model::Scope;
use crate::{app, engine, requirements};

/// What a press of a button asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Action {
    /// The primary button.
    Primary,
    /// The secondary button.
    Secondary,
    /// The Cancel button.
    Cancel,
    /// The Close button of the caption.
    Close,
    /// The Minimize button of the caption.
    Minimize,
    /// The safe button of the dialog.
    DialogSafe,
    /// The other button of the dialog.
    DialogConfirm,
}

/// A dialog.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Dialog {
    /// Which question.
    pub(crate) kind: DialogKind,
    /// When it opened.
    pub(crate) opened: Instant,
}

/// Question of a dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DialogKind {
    /// Cancel the installation.
    CancelInstall,
    /// Stop the undo.
    CancelUndo,
    /// Close the setup on a screen that changed nothing.
    Close,
    /// Undo the setup that finished in this window.
    ConfirmUndo,
}

/// The buttons of the footer for a screen.
#[derive(Debug, Clone, Default)]
pub(crate) struct Footer {
    /// Label, enabled, shield.
    pub(crate) primary: Option<(String, bool, bool)>,
    /// Label, ghost.
    pub(crate) secondary: Option<(String, bool)>,
    /// Label.
    pub(crate) cancel: Option<String>,
}

impl App {
    /// The buttons of the footer of the current screen.
    pub(crate) fn footer(&self) -> Footer {
        let label = |text: &str| Some(text.to_string());
        match self.screen {
            Screen::Welcome => Footer {
                primary: Some((
                    "Next".into(),
                    !requirements::blocked(&self.requirements),
                    false,
                )),
                secondary: None,
                cancel: label("Cancel"),
            },
            Screen::Licence => Footer {
                primary: Some(("Next".into(), true, false)),
                secondary: Some(("Back".into(), false)),
                cancel: label("Cancel"),
            },
            Screen::Location => Footer {
                primary: Some(("Next".into(), self.location.issue.is_none(), false)),
                secondary: Some(("Back".into(), false)),
                cancel: label("Cancel"),
            },
            Screen::Options => Footer {
                primary: Some(("Next".into(), true, false)),
                secondary: Some(("Back".into(), false)),
                cancel: label("Cancel"),
            },
            Screen::Review => Footer {
                primary: Some(("Install".into(), true, self.options.scope == Scope::Machine)),
                secondary: Some(("Back".into(), false)),
                cancel: label("Cancel"),
            },
            Screen::Install => Footer {
                primary: None,
                secondary: None,
                cancel: label("Cancel"),
            },
            Screen::Finish => Footer {
                primary: Some(("Close".into(), true, false)),
                secondary: Some(("Undo this setup".into(), true)),
                cancel: None,
            },
            Screen::Error => Footer {
                primary: Some(("Try again".into(), true, false)),
                secondary: Some(("Copy the log".into(), false)),
                cancel: label("Close"),
            },
            Screen::Maintenance => self.maintenance_footer(),
            Screen::Removed => Footer {
                primary: Some(("Close".into(), true, false)),
                secondary: None,
                cancel: None,
            },
        }
    }

    /// The buttons of the maintenance screen: Undo setup, Restore, Update or Repair.
    fn maintenance_footer(&self) -> Footer {
        let primary = match (
            self.maintenance,
            self.existing
                .as_ref()
                .map(|existing| existing.version.as_str()),
        ) {
            (Maintenance::Undo, _) => "Undo setup",
            (Maintenance::Restore, _) => "Restore",
            (_, Some(version)) if version != app::VERSION => "Update",
            _ => "Repair",
        };
        Footer {
            primary: Some((
                primary.into(),
                true,
                self.existing
                    .as_ref()
                    .is_some_and(|existing| existing.scope == Scope::Machine),
            )),
            secondary: None,
            cancel: Some("Close".to_string()),
        }
    }

    /// Runs the action of a press.
    pub(super) fn act(&mut self, action: Action, context: &egui::Context) {
        if let Some(dialog) = self.dialog {
            self.act_on_dialog(dialog, action, context);
            return;
        }
        match action {
            Action::Minimize => context.send_viewport_cmd(ViewportCommand::Minimized(true)),
            Action::Close => {
                if matches!(self.screen, Screen::Finish | Screen::Removed) {
                    self.finish_and_exit(context);
                } else {
                    self.ask_close();
                }
            }
            Action::Cancel => {
                if matches!(self.screen, Screen::Error | Screen::Maintenance) {
                    self.exit(context, i32::from(self.screen == Screen::Error));
                } else {
                    self.ask_close();
                }
            }
            Action::Primary => self.primary(context),
            Action::Secondary => self.secondary(context),
            Action::DialogSafe | Action::DialogConfirm => {}
        }
    }

    /// Runs the action of a press while a dialog is open: the safe button closes the dialog, the
    /// other button does what the dialog asks.
    fn act_on_dialog(&mut self, dialog: Dialog, action: Action, context: &egui::Context) {
        match action {
            Action::DialogSafe => self.dialog = None,
            Action::DialogConfirm => {
                self.dialog = None;
                match dialog.kind {
                    DialogKind::Close => self.exit(context, 0),
                    DialogKind::ConfirmUndo => {
                        self.flow = Flow::Maintenance;
                        self.index = 0;
                        self.maintenance = Maintenance::Undo;
                        self.go(1);
                    }
                    DialogKind::CancelInstall | DialogKind::CancelUndo => {
                        self.run.cancelling = true;
                        if let Some(runner) = &self.runner {
                            runner.cancel();
                        }
                    }
                }
            }
            _ => {}
        }
    }

    /// Opens the dialog that confirms leaving: cancelling the run in progress, or closing the setup.
    fn ask_close(&mut self) {
        let kind = match (self.screen, self.run.mode) {
            (Screen::Install, RunMode::Install) => DialogKind::CancelInstall,
            (Screen::Install, RunMode::Undo) => DialogKind::CancelUndo,
            // Restore swaps two folders in a moment and cannot stop halfway.
            (Screen::Install, RunMode::Restore) => return,
            _ => DialogKind::Close,
        };
        self.dialog = Some(Dialog {
            kind,
            opened: Instant::now(),
        });
        self.dialog_focus_pending = true;
    }

    /// Runs the primary button of the current screen when it is enabled.
    fn primary(&mut self, context: &egui::Context) {
        let footer = self.footer();
        if footer
            .primary
            .as_ref()
            .is_none_or(|(_, enabled, _)| !enabled)
        {
            return;
        }
        match self.screen {
            Screen::Finish | Screen::Removed => self.finish_and_exit(context),
            Screen::Error if self.run.mode == RunMode::Restore => {
                self.flow = Flow::Maintenance;
                self.index = 1;
                self.enter(Screen::Install);
                self.begin_run();
            }
            Screen::Error => {
                self.flow = Flow::Install;
                self.index = 5;
                self.enter(Screen::Install);
                self.begin_run();
            }
            Screen::Maintenance => {
                if self.maintenance == Maintenance::Undo {
                    self.index = 0;
                    self.go(1);
                } else if self.maintenance == Maintenance::Restore {
                    self.flow = Flow::Maintenance;
                    self.index = 1;
                    self.enter(Screen::Install);
                    self.begin_run();
                } else {
                    if let Some(recorded) = self
                        .existing
                        .as_ref()
                        .and_then(|existing| engine::recorded_options(&existing.root))
                    {
                        self.options = recorded;
                    }
                    self.flow = Flow::Install;
                    self.index = 5;
                    self.enter(Screen::Install);
                    self.begin_run();
                }
            }
            Screen::Install => {}
            _ => self.go(1),
        }
    }

    /// Runs the secondary button of the current screen.
    fn secondary(&mut self, context: &egui::Context) {
        match self.screen {
            Screen::Finish => {
                self.dialog = Some(Dialog {
                    kind: DialogKind::ConfirmUndo,
                    opened: Instant::now(),
                });
                self.dialog_focus_pending = true;
            }
            Screen::Error => {
                let text = self.run.text.join("\n");
                context.copy_text(text);
                self.copied = Some(Instant::now());
            }
            Screen::Licence | Screen::Location | Screen::Options | Screen::Review => self.go(-1),
            _ => {}
        }
    }

    /// Finishes the setup: runs the actions that the user ticked and closes the window.
    fn finish_and_exit(&mut self, context: &egui::Context) {
        if self.screen == Screen::Finish
            && let Some(summary) = &self.summary
        {
            let bin = std::path::PathBuf::from(&summary.bin);
            if self.finish_checks[0] {
                launch_terminal(&bin.join("nurt.exe"), self.options.terminal_profile);
            }
            if self.finish_checks[1] {
                app::launch_with_shell(
                    &std::path::PathBuf::from(&summary.root)
                        .join("doc")
                        .join("index.html"),
                );
            }
        }
        self.exit(context, 0);
    }

    /// Sets the exit code of the process and closes the window.
    fn exit(&mut self, context: &egui::Context, code: i32) {
        EXIT_CODE.store(code, Ordering::SeqCst);
        context.send_viewport_cmd(ViewportCommand::Close);
    }
}

/// Opens a terminal with `nurt.exe`: a tab of Windows Terminal with the profile of the program
/// when the profile was chosen, otherwise a console window.
///
/// The tab gets `exe` as its command line besides the profile. A Windows Terminal that was open
/// before the setup wrote the fragment does not know the profile yet and opens its default one,
/// so the profile alone would start another shell. When Windows Terminal cannot be started, or
/// the path holds `;`, which Windows Terminal reads as the separator of its commands, the console
/// window is opened instead.
fn launch_terminal(exe: &std::path::Path, profile: bool) {
    use std::os::windows::process::CommandExt;
    let user = crate::model::UserPaths::current();
    let separator = crate::shortcuts::TERMINAL_COMMAND_SEPARATOR;
    let in_terminal = profile
        && !exe.to_string_lossy().contains(separator)
        && crate::paths::terminal_installed(&user)
        && std::process::Command::new(crate::paths::terminal_executable(&user))
            .args(["-p", crate::textedit::PROFILE_NAME])
            .arg(exe)
            .spawn()
            .is_ok();
    if !in_terminal {
        let mut command = std::process::Command::new("cmd.exe");
        command.args(["/C", "start", "Danaco Nurt"]).arg(exe);
        command.creation_flags(0x0800_0000);
        let _ = command.spawn();
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
