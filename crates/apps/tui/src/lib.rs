//! The terminal UI (`vc tui`): one screen per tab (Run, Explore, History, Load, Import, Call), drawn
//! with `ratatui` over `crossterm`; and the guide (`vc guide`), a tutorial of lessons the
//! learner works through in their own editor, checked as they go ([`guide`]).
//!
//! [`Tui`] holds the state and draws it; it does no I/O, so a test drives it with key events
//! and the engine's [`Update`]s and renders it to a test backend. A key that needs the engine
//! gives back an [`Ask`]. [`run`] owns the terminal and the engine: it reads keys on a
//! blocking task, carries out each ask on a task of its own and redraws after every key and
//! update, so the UI never waits on I/O.
//!
//! ```
//! use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
//! use vc_tui::{Ask, Tui, TuiOptions};
//!
//! let mut tui = Tui::new(TuiOptions::new("shop", vec!["staging".to_owned()]));
//! assert_eq!(tui.tab(), "Run");
//! let ask = tui.press(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
//! let Some(Ask::Run(request)) = ask else { panic!("`a` runs every test") };
//! assert_eq!(request.plan.profiles, ["staging"]);
//! ```

mod app;
mod attempts;
mod call_screen;
mod call_view;
mod check_line;
mod clipboard;
mod detail_view;
mod diff_view;
mod driver;
mod driver_call;
mod driver_edit;
mod driver_explore;
mod driver_history;
mod driver_import;
mod driver_load;
mod driver_run;
mod edit_session;
mod edit_view;
mod error;
mod excerpt;
mod exchange_model;
mod exchange_store;
mod exchange_view;
mod explore_screen;
mod explore_view;
mod filter;
mod grid_view;
mod guide_answers;
mod guide_check;
mod guide_command;
mod guide_files;
mod guide_lesson;
mod guide_link;
mod guide_look;
mod guide_screen;
mod guide_terminal;
mod guide_view;
mod guide_yaml;
mod help_view;
mod history_filter;
mod history_model;
mod history_screen;
mod history_view;
mod hit;
mod import_screen;
mod import_view;
mod input;
mod keymap;
mod load_dashboard;
mod load_screen;
mod load_view;
mod nav;
mod overview_view;
mod palette;
mod request_order;
mod run_keys;
mod run_model;
mod run_screen;
mod run_selection;
mod run_tree;
mod run_view;
mod screen;
mod step_line;
mod summary_view;
mod tabs;
mod terminal;
mod text_area;
mod theme;
mod transcript_model;
mod transcript_view;
mod view;

pub use app::{Tui, TuiOptions};
pub use error::TuiError;
pub use guide_answers::{Answer, answers};
pub use guide_files::{Progress, Start, prepare};
pub use guide_lesson::{Lesson, find, lessons};
pub use guide_terminal::guide;
pub use palette::{Depth, Palette, Theme};
pub use screen::{Ask, Flight, SourceRead, Update};
pub use terminal::{Quit, run};
