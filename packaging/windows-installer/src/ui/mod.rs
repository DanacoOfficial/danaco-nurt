// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// https://github.com/DanacoOfficial | support@danaco-group.pl
//
// Module:           packaging/windows-installer/src/ui/mod.rs
// Responsibility:   Interface of the wizard: a window drawn by egui in the design of the production identity, with the flows of the setup.
// Dependencies:     none
// Author:           Danaco Official
// Version:          0.1.13, 2026-11-29
// License:          see the LICENSE file or https://www.danaco-group.pl

//! Interface of the wizard.
//!
//! The window is drawn, not assembled from system controls: the rail, the screens, the splash and
//! the dialogs follow `design/installer/` of the identity pack (960 x 600 points, Geist and Geist
//! Mono, the cut at the slope 3 : 4, the chevron as the only marker). The tree of UI Automation
//! comes from AccessKit through egui. The engine runs in the background (`app::Runner`); the
//! interface only follows its events.

#![allow(
    clippy::too_many_arguments,
    reason = "the components of the design take the parts of a control as separate values"
)]
#![allow(
    clippy::cognitive_complexity,
    reason = "a screen is one drawing routine at the coordinates of the design"
)]
#![allow(
    clippy::type_complexity,
    reason = "the table of the choices of a screen is written as it is drawn"
)]

mod actions;
mod choices;
mod chrome;
mod draw;
mod input;
mod mark;
mod motion;
mod rail;
mod raster;
mod run_view;
mod screens;
mod shape;
mod splash;
mod svg_path;
mod theme;
mod widgets;
mod window;

use std::sync::atomic::{AtomicI32, Ordering};
use std::time::Instant;

use eframe::egui;

use crate::app::{Runner, Startup};
use crate::model::{Existing, FinishEvent, LocationReport, Options, Requirement, Scope, Summary};
use crate::{app, location, payload, requirements};
use mark::Art;
use theme::{Palette, WINDOW_H, WINDOW_W};

pub(crate) use actions::{Action, Dialog, DialogKind};
pub(crate) use run_view::{RunMode, RunView};

/// Exit code of the process, set by the interface.
static EXIT_CODE: AtomicI32 = AtomicI32::new(0);

/// A screen of the wizard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Screen {
    /// Welcome and requirements.
    Welcome,
    /// Licence.
    Licence,
    /// Location and scope.
    Location,
    /// Options.
    Options,
    /// Review of the setup log to be written.
    Review,
    /// Installing or removing.
    Install,
    /// The program is installed.
    Finish,
    /// The setup stopped.
    Error,
    /// Repair, Update, Restore or Undo.
    Maintenance,
    /// The program was removed, or the previous version was put back.
    Removed,
}

/// The flow that the rail shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Flow {
    /// Welcome to Finish.
    Install,
    /// Maintenance, Undo, Done.
    Maintenance,
}

/// What the maintenance screen asks for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Maintenance {
    /// Install the same version again, or update.
    Repair,
    /// Undo the setup.
    Undo,
    /// Put back the previous version that the last update kept.
    Restore,
}

/// The transition between two screens.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Transition {
    /// The screen that leaves.
    pub(crate) from: Screen,
    /// When the transition began.
    pub(crate) started: Instant,
}

/// The licence text and the offset of its box. The Apache License, Version 2.0 needs no
/// acceptance, so the text never holds the reader back.
pub(crate) struct Licence {
    /// LICENSE and NOTICE.
    pub(crate) text: String,
    /// Offset of the text box.
    pub(crate) scroll: f32,
    /// Height of the text.
    pub(crate) content: f32,
}

/// State of the application.
pub(crate) struct App {
    pub(crate) startup: Startup,
    pub(crate) pal: Palette,
    pub(crate) art: Option<Art>,
    pub(crate) flow: Flow,
    pub(crate) index: usize,
    pub(crate) screen: Screen,
    pub(crate) transition: Option<Transition>,
    pub(crate) options: Options,
    pub(crate) licence: Licence,
    pub(crate) requirements: Vec<Requirement>,
    pub(crate) location: LocationReport,
    location_key: (String, Scope),
    pub(crate) required_space: u64,
    pub(crate) existing: Option<Existing>,
    pub(crate) maintenance: Maintenance,
    pub(crate) run: RunView,
    runner: Option<Runner>,
    pub(crate) summary: Option<Summary>,
    pub(crate) failure: Option<FinishEvent>,
    pub(crate) finish_checks: [bool; 2],
    pub(crate) dialog: Option<Dialog>,
    pub(crate) dialog_focus_pending: bool,
    pub(crate) pending: Option<Action>,
    pub(crate) scroll: f32,
    pub(crate) max_scroll: f32,
    pub(crate) keyboard: bool,
    pub(crate) copied: Option<Instant>,
    splash_started: Option<Instant>,
    splash_offset: f32,
    splash_done: bool,
    corners_set: bool,
    palette_checked: Instant,
    pub(crate) removed_from: Option<Existing>,
    ctx_handle: Option<egui::Context>,
}

/// Title of the window.
pub(crate) const TITLE: &str = "Danaco Nurt Setup";

impl App {
    /// The state of a new window: the flow that the installation on disk asks for, the options of
    /// the command line and the checks of the default folder.
    fn new(startup: Startup, context: &egui::Context) -> Self {
        theme::install_fonts(context);
        let existing = startup
            .existing
            .clone()
            .filter(|existing| existing.setup_log_ok);
        let options = initial_options(&startup);
        let (flow, screen) = initial_flow(existing.as_ref());
        let required_space = requirements::required_space_for(options.docs);
        let requirements = requirements::check(
            &crate::paths::default_bin(options.scope, &startup.user),
            options.docs,
        );
        let location = location::check(&options, &startup.user, startup.elevated, required_space);
        let can_restore = existing
            .as_ref()
            .is_some_and(|existing| !existing.previous.is_empty());
        let maintenance = if startup.cli.restore && can_restore {
            Maintenance::Restore
        } else if startup.cli.undo || !payload::present() {
            Maintenance::Undo
        } else {
            Maintenance::Repair
        };
        let splash_started = (!startup.cli.no_animation).then(Instant::now);
        Self {
            pal: Palette::current(),
            art: None,
            flow,
            index: 0,
            screen,
            transition: None,
            location_key: (options.dir.clone(), options.scope),
            options,
            licence: initial_licence(),
            requirements,
            location,
            required_space,
            existing,
            maintenance,
            run: RunView::new(RunMode::Install),
            runner: None,
            summary: None,
            failure: None,
            finish_checks: [true, false],
            dialog: None,
            dialog_focus_pending: false,
            pending: None,
            scroll: 0.0,
            max_scroll: 0.0,
            keyboard: false,
            copied: None,
            splash_started,
            splash_offset: 0.0,
            splash_done: splash_started.is_none(),
            corners_set: false,
            palette_checked: Instant::now(),
            removed_from: None,
            ctx_handle: None,
            startup,
        }
    }

    /// The steps of the rail for the flow.
    pub(crate) fn steps(&self) -> Vec<String> {
        let names: &[&str] = match self.flow {
            Flow::Install => &[
                "Welcome", "Licence", "Location", "Options", "Review", "Install", "Finish",
            ],
            Flow::Maintenance if self.maintenance == Maintenance::Restore => {
                &["Maintenance", "Restore", "Done"]
            }
            Flow::Maintenance => &["Maintenance", "Undo", "Done"],
        };
        names.iter().map(|name| (*name).to_string()).collect()
    }

    /// The screens of the flow in order.
    fn order(flow: Flow) -> &'static [Screen] {
        match flow {
            Flow::Install => &[
                Screen::Welcome,
                Screen::Licence,
                Screen::Location,
                Screen::Options,
                Screen::Review,
                Screen::Install,
                Screen::Finish,
            ],
            Flow::Maintenance => &[Screen::Maintenance, Screen::Install, Screen::Removed],
        }
    }

    /// Opens a screen with the transition of the design.
    pub(crate) fn enter(&mut self, screen: Screen) {
        if screen != self.screen {
            self.transition = Some(Transition {
                from: self.screen,
                started: Instant::now(),
            });
        }
        self.screen = screen;
        self.scroll = 0.0;
        self.max_scroll = 0.0;
        if screen == Screen::Location {
            self.refresh_location(true);
        }
    }

    /// Moves in the flow by a step.
    pub(crate) fn go(&mut self, delta: i32) {
        let order = Self::order(self.flow);
        let next = self.index as i32 + delta;
        if next < 0 || next as usize >= order.len() {
            return;
        }
        self.index = next as usize;
        self.enter(order[self.index]);
        if self.screen == Screen::Install {
            self.begin_run();
        }
    }

    /// Checks the folder again when the choices changed.
    pub(crate) fn refresh_location(&mut self, force: bool) {
        let key = (self.options.dir.clone(), self.options.scope);
        if force || key != self.location_key {
            self.location_key = key;
            self.required_space = requirements::required_space_for(self.options.docs);
            self.location = location::check(
                &self.options,
                &self.startup.user,
                self.startup.elevated,
                self.required_space,
            );
        }
    }
}

/// The options of a new window: those of the command line over the choices of an installation on
/// disk, or those that a restarted setup recorded.
fn initial_options(startup: &Startup) -> Options {
    // The documentation of the archive is offline HTML of some 200 files: the wizard offers it
    // as an option that the user switches on; the silent mode installs it unless `--no-docs`.
    // An installation on disk keeps its choices: those of its setup log, or those that its files
    // show when the setup log is missing or has an older format.
    let base = match &startup.existing {
        Some(existing) => crate::engine::installed_options(&existing.root, existing.scope),
        None => Options {
            docs: false,
            ..Options::default()
        },
    };
    let mut options = crate::cli::options_of(&startup.cli, base);
    if let Some(recorded) = startup.resume.clone() {
        options = recorded;
    }
    options
}

/// The flow and the first screen: maintenance when an installation is on disk, otherwise the
/// installation from the welcome screen.
fn initial_flow(existing: Option<&Existing>) -> (Flow, Screen) {
    if existing.is_some() {
        (Flow::Maintenance, Screen::Maintenance)
    } else {
        (Flow::Install, Screen::Welcome)
    }
}

/// The licence of the archive.
fn initial_licence() -> Licence {
    Licence {
        text: load_licence(),
        scroll: 0.0,
        content: 0.0,
    }
}

/// The text of LICENSE and NOTICE of the archive, or a note with the address of the licence when
/// the archive does not hold them.
fn load_licence() -> String {
    match (payload::read_text("LICENSE"), payload::read_text("NOTICE")) {
        (Ok(license), Ok(notice)) => format!("{}\n\n{}\n\n{}", license.trim_end(), "-".repeat(60), notice.trim_end()),
        _ => "The text of the licence could not be read from the package.\nThe licence of Danaco Nurt is the Apache License, Version 2.0: https://www.apache.org/licenses/LICENSE-2.0\n".to_string(),
    }
}

/// Opens the window and runs the wizard; returns the exit code of the process.
pub(crate) fn run(startup: Startup) -> i32 {
    let from_temp = startup.cli.from_temp.clone();
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title(TITLE)
            .with_inner_size([WINDOW_W, WINDOW_H])
            .with_min_inner_size([WINDOW_W, WINDOW_H])
            .with_max_inner_size([WINDOW_W, WINDOW_H])
            .with_resizable(false)
            .with_maximize_button(false)
            .with_decorations(false),
        centered: true,
        multisampling: 0,
        ..eframe::NativeOptions::default()
    };
    let result = eframe::run_native(
        TITLE,
        options,
        Box::new(|creation| {
            let mut app = App::new(startup, &creation.egui_ctx);
            app.ctx_handle = Some(creation.egui_ctx.clone());
            Ok(Box::new(app))
        }),
    );
    if let Some(copy) = from_temp {
        app::delete_after_exit(&[copy]);
    }
    match result {
        Ok(()) => EXIT_CODE.load(Ordering::SeqCst),
        Err(error) => {
            crate::logfile::line(&format!("window failed: {error}"));
            crate::sys::error_box(
                "Danaco Nurt",
                "The window of the setup cannot start: the graphics of this PC are not available to it.\n\nUse the silent mode instead: setup.exe /S",
            );
            3
        }
    }
}

// Copyright (c) 2026 Danaco Official | Danaco Holding Group Sp. z o.o. All rights reserved.
// Use is subject to license terms: see the LICENSE file or https://www.danaco-group.pl
// Support: support@danaco-group.pl
