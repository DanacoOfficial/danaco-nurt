// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/run_view.rs
// Responsibility:   Run of the wizard: starts the installation or the undo in the background and follows its events on the screen of progress.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-12-18
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Run of the wizard.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use eframe::egui;

use super::{App, Flow, Maintenance, Screen, screens};
use crate::app;
use crate::model::{Existing, FinishEvent, LogLine, Scope, StageState, WorkerEvent};

/// What a run does, for the screen of progress.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum RunMode {
    /// Installs.
    Install,
    /// Removes.
    Undo,
    /// Puts the previous version back.
    Restore,
}

/// The view of a run.
pub(crate) struct RunView {
    /// What the run does.
    pub(crate) mode: RunMode,
    /// Progress that the engine reported.
    pub(crate) target: f32,
    /// Progress that is shown, eased toward the target.
    pub(crate) shown: f32,
    /// Name of the stage that is shown.
    pub(crate) stage: String,
    /// The run is undoing its changes.
    pub(crate) rollback: bool,
    /// Lines of the log.
    pub(crate) log: Vec<LogLine>,
    /// The log as text, for the clipboard.
    pub(crate) text: Vec<String>,
    /// States of the stages.
    pub(crate) stages: HashMap<String, StageState>,
    /// When the end event arrived.
    pub(crate) ended: Option<Instant>,
    /// The end event.
    pub(crate) end: Option<FinishEvent>,
    /// The user asked to cancel.
    pub(crate) cancelling: bool,
}

impl RunView {
    /// The view of a run that has not reported anything yet.
    pub(super) fn new(mode: RunMode) -> Self {
        Self {
            mode,
            target: 0.0,
            shown: 0.0,
            stage: String::new(),
            rollback: false,
            log: Vec::new(),
            text: Vec::new(),
            stages: HashMap::new(),
            ended: None,
            end: None,
            cancelling: false,
        }
    }
}

impl App {
    /// Starts the run that the current flow asks for.
    pub(super) fn begin_run(&mut self) {
        let mode = match (self.flow, self.maintenance) {
            (Flow::Maintenance, Maintenance::Restore) => RunMode::Restore,
            (Flow::Maintenance, _) => RunMode::Undo,
            _ => RunMode::Install,
        };
        self.run = RunView::new(mode);
        self.failure = None;
        let context = self.context();
        let repaint = move || context.request_repaint();
        let user = self.startup.user.clone();
        self.runner = Some(match mode {
            RunMode::Install => app::start_install(self.options.clone(), user, repaint),
            RunMode::Undo => match self.existing.clone() {
                Some(existing) => {
                    self.removed_from = Some(existing.clone());
                    app::start_undo(&existing, self.startup.cli.remove_config, user, repaint)
                }
                None => app::start_undo(
                    &Existing {
                        version: String::new(),
                        root: Default::default(),
                        scope: Scope::User,
                        entries: 0,
                        setup_log_ok: false,
                        previous: String::new(),
                    },
                    false,
                    user,
                    repaint,
                ),
            },
            RunMode::Restore => {
                let existing = self.existing.clone().unwrap_or_else(|| Existing {
                    version: String::new(),
                    root: Default::default(),
                    scope: Scope::User,
                    entries: 0,
                    setup_log_ok: false,
                    previous: String::new(),
                });
                app::start_restore(&existing, user, repaint)
            }
        });
    }

    /// The context of the window, for the repaints that the run asks for.
    fn context(&self) -> egui::Context {
        self.ctx_handle.clone().unwrap_or_default()
    }

    /// Takes the events of the run.
    pub(super) fn poll(&mut self) {
        let Some(runner) = &self.runner else { return };
        let mut events = Vec::new();
        while let Ok(event) = runner.events.try_recv() {
            events.push(event);
        }
        for event in events {
            match event {
                WorkerEvent::Progress(progress) => {
                    self.run.target = progress.overall;
                    self.run.rollback = progress.state == StageState::Rollback;
                    self.run
                        .stages
                        .insert(progress.stage.clone(), progress.state);
                    self.run.stage =
                        screens::stage_label(self.run.mode, &progress.stage, progress.state);
                    for line in progress.log {
                        self.run.text.push(screens::log_text(&line));
                        self.run.log.push(line);
                    }
                }
                WorkerEvent::Finish(finish) => {
                    app::log_finish(&finish);
                    self.run.end = Some(finish);
                    self.run.ended = Some(Instant::now());
                }
            }
        }
    }

    /// Moves on when the run has ended and the bar has caught up.
    pub(super) fn settle_run(&mut self, dt: f32) {
        let ease = 1.0 - (-dt * 9.0).exp();
        self.run.shown += (self.run.target - self.run.shown) * ease;
        let Some(end) = self.run.end.clone() else {
            return;
        };
        let Some(ended) = self.run.ended else { return };
        if end.ok {
            self.run.target = 1.0;
        }
        let caught_up = (self.run.target - self.run.shown).abs() < 0.004;
        if !caught_up || ended.elapsed() < Duration::from_millis(420) {
            return;
        }
        self.runner = None;
        self.run.ended = None;
        if end.ok {
            self.summary = end.summary.clone();
            if self.run.mode == RunMode::Restore {
                self.existing = app::find_existing();
                self.index = Self::order(Flow::Maintenance).len() - 1;
                self.enter(Screen::Removed);
            } else if self.run.mode == RunMode::Install {
                self.existing = Some(Existing {
                    version: app::VERSION.to_string(),
                    root: end
                        .summary
                        .as_ref()
                        .map(|summary| summary.root.clone().into())
                        .unwrap_or_default(),
                    scope: self.options.scope,
                    entries: end
                        .summary
                        .as_ref()
                        .map_or(0, |summary| summary.entries as usize),
                    setup_log_ok: true,
                    previous: end
                        .summary
                        .as_ref()
                        .and_then(|summary| {
                            crate::engine::previous_version(std::path::Path::new(&summary.root))
                        })
                        .unwrap_or_default(),
                });
                self.index = Self::order(Flow::Install).len() - 1;
                self.enter(Screen::Finish);
            } else {
                self.existing = None;
                self.index = Self::order(Flow::Maintenance).len() - 1;
                self.enter(Screen::Removed);
            }
        } else if end.cancelled && end.rolled_back {
            if self.run.mode == RunMode::Install {
                self.index = 4;
                self.flow = Flow::Install;
                self.enter(Screen::Review);
            } else {
                self.existing = app::find_existing().filter(|existing| existing.setup_log_ok);
                self.index = 0;
                self.enter(if self.existing.is_some() {
                    Screen::Maintenance
                } else {
                    Screen::Removed
                });
            }
        } else {
            self.failure = Some(end);
            self.enter(Screen::Error);
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
