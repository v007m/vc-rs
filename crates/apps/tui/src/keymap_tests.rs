use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::{Binding, KeyHelp, find, helps};
use crate::{Tui, TuiOptions, app, explore_screen, history_screen, import_screen, load_screen, run_keys};

/// Each code of `table` sets off the binding listing it, not one before it.
fn each_code_is_its_own<S>(table: &[Binding<S>]) {
    for binding in table {
        for code in binding.codes {
            let found = find(table, *code).map(|found| found.key);
            assert_eq!(found, Some(binding.key), "{code:?} is taken by another binding");
        }
    }
}

/// The screen of `tui` as text, `size` wide and tall.
fn screen(tui: &Tui, (width, height): (u16, u16)) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, height)).unwrap();
    terminal.draw(|frame| tui.draw(frame)).unwrap();
    let buffer = terminal.backend().buffer();
    let rows = (0..height).map(|y| (0..width).map(|x| buffer[(x, y)].symbol()).collect::<String>());
    rows.collect::<Vec<_>>().join("\n")
}

fn press(tui: &mut Tui, code: KeyCode) {
    tui.press(KeyEvent::new(code, KeyModifiers::NONE));
}

#[test]
fn every_code_sets_off_the_binding_that_lists_it() {
    each_code_is_its_own(&app::KEYMAP);
    each_code_is_its_own(&run_keys::KEYMAP);
    each_code_is_its_own(&run_keys::TREE);
    each_code_is_its_own(&run_keys::TEST);
    each_code_is_its_own(&run_keys::EXCHANGE);
    each_code_is_its_own(&explore_screen::KEYMAP);
    each_code_is_its_own(&history_screen::KEYMAP);
    each_code_is_its_own(&load_screen::KEYMAP);
    each_code_is_its_own(&import_screen::KEYMAP);
}

#[test]
fn every_binding_is_in_its_tabs_footer_and_help() {
    let tables: [Vec<KeyHelp>; 5] = [
        [helps(&run_keys::TREE), helps(&run_keys::KEYMAP)].concat(),
        helps(&explore_screen::KEYMAP),
        helps(&history_screen::KEYMAP),
        helps(&load_screen::KEYMAP),
        helps(&import_screen::KEYMAP),
    ];
    let mut tui = Tui::new(TuiOptions::new("shop", Vec::new()));
    for (tab, table) in tables.iter().enumerate() {
        press(&mut tui, KeyCode::Char(char::from(b'1' + u8::try_from(tab).unwrap())));
        let shown = screen(&tui, (240, 30));
        let footer = shown.lines().last().unwrap_or_default();
        press(&mut tui, KeyCode::Char('?'));
        let help = screen(&tui, (240, 30));
        press(&mut tui, KeyCode::Esc);
        for (key, label) in table {
            assert!(footer.contains(&format!("{key}  {label}")), "{key} {label} is in the footer: {footer}");
            assert!(help.contains(key) && help.contains(label), "{key} {label} is in the help:\n{help}");
        }
        for (key, label) in helps(&app::KEYMAP) {
            assert!(help.contains(key) && help.contains(label), "{key} {label} is in the help:\n{help}");
        }
    }
}

#[test]
fn a_key_no_binding_lists_sets_off_nothing() {
    assert!(find(&run_keys::KEYMAP, KeyCode::Char('z')).is_none());
    assert!(find(&app::KEYMAP, KeyCode::Char('z')).is_none());
}
