use std::path::PathBuf;

use super::{After, Command, Grant, Input, Lifecycle, Origin, Phase, Question, Request, Schedules, transition};
use crate::deep_link::View;
use crate::state::{self, Place, RECENT};

fn path(name: &str) -> PathBuf {
    PathBuf::from(format!("/work/{name}"))
}

/// The app serving `shop`, after its first bind (generation 1), with `users` opened before.
fn serving(dock: bool) -> Lifecycle {
    let (state, _) = run(Lifecycle::new(vec![path("users")], dock), [bound("shop", 1), Input::PageLoaded]);
    state
}

fn place(name: &str) -> Place {
    Place::Folder(path(name))
}

fn bound(name: &str, generation: u64) -> Input {
    Input::Bound { project: place(name), generation }
}

fn link(name: &str, view: Option<View>) -> Input {
    Input::Open(Request { project: place(name), view, origin: Origin::Link })
}

/// A link to `folder`, which can be inside a project.
fn link_to(folder: PathBuf, view: Option<View>) -> Input {
    Input::Open(Request { project: Place::Folder(folder), view, origin: Origin::Link })
}

fn chosen(name: &str) -> Input {
    Input::Open(Request::chosen(path(name)))
}

/// Feeds `inputs` in order; the commands of the last one.
fn run(state: Lifecycle, inputs: impl IntoIterator<Item = Input>) -> (Lifecycle, Vec<Command>) {
    inputs.into_iter().fold((state, Vec::new()), |(state, _), input| transition(state, input))
}

#[test]
fn the_first_bind_remembers_the_project_without_loading_the_open_window() {
    let (state, commands) = transition(Lifecycle::new(vec![path("users")], false), bound("shop", 1));
    assert_eq!(state.phase, Phase::Serving);
    assert_eq!(commands, [Command::Remember(vec![path("shop"), path("users")])]);
}

#[test]
fn opening_another_project_stops_the_server_then_binds_it_and_loads_the_window() {
    let (state, commands) = transition(serving(false), chosen("users"));
    assert_eq!(commands, [Command::Stop]);
    assert_eq!(state.phase, Phase::Switching(Request::chosen(path("users"))));
    let (state, commands) = transition(state, Input::Stopped);
    assert_eq!(commands, [Command::Runs(0), Command::Bind(place("users"), Grant::any(Schedules::Run))]);
    assert_eq!(state.phase, Phase::Starting);
    let (state, commands) = transition(state, bound("users", 2));
    assert_eq!(commands, [Command::Load, Command::Remember(vec![path("users"), path("shop")])]);
    assert_eq!(state.phase, Phase::Serving);
}

#[test]
fn switching_with_runs_in_flight_asks_first_and_a_no_keeps_the_project() {
    let state = run(serving(false), [Input::RunStarted(1), Input::RunStarted(1)]).0;
    let (state, commands) = transition(state, chosen("users"));
    assert_eq!(commands, [Command::Show, Command::Ask(Question::StopRuns(2))]);
    let (state, commands) = transition(state, Input::Answered(false));
    assert_eq!((state.phase, commands), (Phase::Serving, Vec::new()));
    let asked = run(serving(false), [Input::RunStarted(1), chosen("users")]).0;
    let (state, commands) = transition(asked, Input::Answered(true));
    assert_eq!(commands, [Command::Stop]);
    assert_eq!(state.phase, Phase::Switching(Request::chosen(path("users"))));
    assert_eq!(transition(state, Input::Stopped).0.runs, 0);
}

#[test]
fn the_open_project_only_shows_the_window_and_the_view() {
    let (_, commands) = transition(serving(false), link("shop", Some(View::Run(4))));
    assert_eq!(commands, [Command::Show, Command::Navigate(View::Run(4))]);
    let (state, commands) = transition(serving(false), chosen("shop"));
    assert_eq!((state.phase, commands), (Phase::Serving, vec![Command::Show]));
}

#[test]
fn a_link_for_a_project_never_opened_asks_and_a_yes_switches_to_it() {
    let (state, commands) = transition(serving(false), link("stranger", Some(View::Client)));
    assert_eq!(commands, [Command::Show, Command::Ask(Question::OpenUnknown(path("stranger")))]);
    let request = Request { project: place("stranger"), view: Some(View::Client), origin: Origin::Confirmed };
    assert_eq!(state.phase, Phase::Asking(After::Open(request.clone())));
    let (state, commands) = transition(state, Input::Answered(true));
    assert_eq!((state.phase.clone(), commands), (Phase::Switching(request), vec![Command::Stop]));
    let (state, _) = run(state, [Input::Stopped, bound("stranger", 2)]);
    let (_, commands) = transition(state, Input::PageLoaded);
    assert_eq!(commands, [Command::Navigate(View::Client)]);
}

#[test]
fn a_link_for_a_recent_project_switches_without_asking() {
    let (state, commands) = transition(serving(false), link("users", None));
    assert_eq!(commands, [Command::Stop]);
    assert!(matches!(state.phase, Phase::Switching(_)));
}

#[test]
fn a_request_while_switching_waits_and_runs_once_the_app_serves() {
    let state = run(serving(false), [chosen("users"), link("shop", Some(View::Run(2)))]).0;
    assert!(matches!(state.phase, Phase::Switching(_)));
    let (state, commands) = run(state, [Input::Stopped, bound("users", 2)]);
    assert_eq!(commands.last(), Some(&Command::Stop), "{commands:?}");
    assert_eq!(
        state.phase,
        Phase::Switching(Request { project: place("shop"), view: Some(View::Run(2)), origin: Origin::Link })
    );
}

#[test]
fn a_no_to_one_question_takes_the_request_that_waited() {
    let state = run(serving(false), [link("stranger", None), chosen("users")]).0;
    let (state, commands) = transition(state, Input::Answered(false));
    assert_eq!(commands, [Command::Stop]);
    assert_eq!(state.phase, Phase::Switching(Request::chosen(path("users"))));
}

#[test]
fn quitting_stops_the_server_then_exits() {
    let (state, commands) = transition(serving(false), Input::QuitRequested);
    assert_eq!((state.phase.clone(), commands), (Phase::Quitting, vec![Command::Stop]));
    assert_eq!(transition(state.clone(), Input::QuitRequested).1, []);
    assert_eq!(transition(state.clone(), chosen("users")).1, []);
    assert_eq!(transition(state, Input::Stopped).1, [Command::Exit]);
}

#[test]
fn quitting_with_runs_in_flight_asks_and_a_no_keeps_serving() {
    let state = run(serving(false), [Input::RunStarted(1)]).0;
    let (state, commands) = transition(state, Input::QuitRequested);
    assert_eq!(commands, [Command::Show, Command::Ask(Question::StopRuns(1))]);
    assert_eq!(transition(state.clone(), Input::Answered(false)).0.phase, Phase::Serving);
    let (state, commands) = transition(state, Input::Answered(true));
    assert_eq!((state.phase, commands), (Phase::Quitting, vec![Command::Stop]));
}

#[test]
fn quitting_while_switching_exits_once_the_stop_is_done() {
    let state = run(serving(false), [chosen("users"), Input::QuitRequested]).0;
    assert_eq!(state.phase, Phase::Quitting);
    assert_eq!(transition(state, Input::Stopped).1, [Command::Exit]);
    let binding = run(serving(false), [chosen("users"), Input::Stopped, Input::QuitRequested]).0;
    assert_eq!(binding.phase, Phase::Quitting);
    let (state, commands) = transition(binding, bound("users", 2));
    assert_eq!((state.phase.clone(), commands), (Phase::Quitting, vec![Command::Stop]));
    assert_eq!(transition(state, Input::Stopped).1, [Command::Exit]);
}

#[test]
fn closing_hides_while_runs_or_schedules_would_stop_and_quits_otherwise() {
    assert_eq!(transition(serving(false), Input::CloseRequested { schedules: true }).1, [Command::Hide]);
    let running = run(serving(false), [Input::RunStarted(1)]).0;
    assert_eq!(transition(running, Input::CloseRequested { schedules: false }).1, [Command::Hide]);
    let (state, commands) = transition(serving(false), Input::CloseRequested { schedules: false });
    assert_eq!((state.phase, commands), (Phase::Quitting, vec![Command::Stop]));
}

#[test]
fn on_macos_closing_always_keeps_the_app_in_the_dock() {
    let (state, commands) = transition(serving(true), Input::CloseRequested { schedules: false });
    assert_eq!((state.phase, commands), (Phase::Serving, vec![Command::Hide]));
    assert_eq!(transition(serving(true), Input::Show).1, [Command::Show]);
}

#[test]
fn runs_are_counted_only_for_the_server_that_serves_now() {
    let (state, commands) = run(serving(false), [Input::RunStarted(1), Input::RunStarted(1)]);
    assert_eq!(commands, [Command::Runs(2)]);
    let (state, commands) = transition(state, Input::RunEnded(1));
    assert_eq!((state.runs, commands), (1, vec![Command::Runs(1)]));
    assert_eq!(transition(state.clone(), Input::RunEnded(7)).1, []);
    assert_eq!(transition(state.clone(), Input::RunStarted(0)).0.runs, 1);
    let (state, _) = run(state, [Input::RunEnded(1), Input::RunEnded(1)]);
    assert_eq!(state.runs, 0);
}

#[test]
fn open_recent_opens_the_nth_remembered_project() {
    let (state, commands) = transition(serving(false), Input::Recent { index: 1, view: None });
    assert_eq!(commands, [Command::Stop]);
    assert_eq!(state.phase, Phase::Switching(Request::chosen(path("users"))));
    assert_eq!(transition(serving(false), Input::Recent { index: 0, view: None }).1, [Command::Show]);
    assert_eq!(transition(serving(false), Input::Recent { index: 9, view: None }).1, []);
}

#[test]
fn the_recent_list_keeps_the_newest_first_once_and_at_most_ten() {
    let many: Vec<PathBuf> = (0..RECENT).map(|n| path(&format!("p{n}"))).collect();
    let (state, _) = transition(Lifecycle::new(many, false), bound("p3", 1));
    let (_, commands) = run(state, [chosen("new"), Input::Stopped, bound("new", 2)]);
    let Some(Command::Remember(recent)) = commands.get(1) else { panic!("{commands:?}") };
    assert_eq!(recent.len(), RECENT);
    assert_eq!(recent[..3], [path("new"), path("p3"), path("p0")]);
}

#[test]
fn a_project_that_cannot_be_served_goes_back_to_the_one_before_else_the_scratch_pad_else_exits() {
    let state = run(serving(false), [chosen("broken"), Input::Stopped]).0;
    let (state, commands) = transition(state, Input::Unbound(place("broken")));
    assert_eq!(commands, [Command::Bind(place("shop"), Grant::any(Schedules::Run))]);
    let (state, commands) = transition(state, Input::Unbound(place("shop")));
    assert_eq!(
        commands,
        [Command::Bind(Place::Scratchpad, Grant::any(Schedules::Run))],
        "the one before cannot be served again"
    );
    let (state, commands) = transition(state, Input::Unbound(Place::Scratchpad));
    assert_eq!((state.phase, commands), (Phase::Quitting, vec![Command::Exit]), "nor can the Scratch Pad");
    let (state, commands) = transition(serving(false), Input::Unbound(place("shop")));
    assert_eq!(commands, [Command::Bind(place("shop"), Grant::any(Schedules::Run))], "tried once more");
    let state = run(state, [Input::Bound { project: Place::Scratchpad, generation: 2 }]).0;
    let state = run(state, [chosen("broken"), Input::Stopped]).0;
    assert_eq!(
        transition(state, Input::Unbound(place("broken"))).1,
        [Command::Bind(Place::Scratchpad, Grant::any(Schedules::Run))],
        "a Scratch Pad that was served is served again"
    );
}

#[test]
fn releasing_a_held_project_that_cannot_be_served_serves_it_held_again() {
    let state = run(serving(false), [link("stranger", None), Input::Answered(true), Input::Stopped]).0;
    let state = run(state, [bound("stranger", 2), Input::PageLoaded, chosen("stranger")]).0;
    let (state, commands) = transition(state, Input::Stopped);
    assert_eq!(
        commands,
        [Command::Runs(0), Command::Bind(place("stranger"), Grant::any(Schedules::Run))],
        "the person releases its schedules"
    );
    let (state, commands) = transition(state, Input::Unbound(place("stranger")));
    assert_eq!(
        commands,
        [Command::Bind(place("stranger"), Grant::any(Schedules::Held))],
        "it is served again, still held"
    );
    let (state, commands) = transition(state, Input::Unbound(place("stranger")));
    assert_eq!(commands, [Command::Bind(Place::Scratchpad, Grant::any(Schedules::Run))]);
    let (state, commands) = transition(state, Input::Unbound(Place::Scratchpad));
    assert_eq!((state.phase, commands), (Phase::Quitting, vec![Command::Exit]));
}

#[test]
fn a_page_load_shows_the_waiting_view_once_and_only_while_serving() {
    assert_eq!(transition(serving(false), Input::PageLoaded).1, []);
    let state = run(serving(false), [chosen("users")]).0;
    let state = run(state, [Input::Stopped]).0;
    assert_eq!(transition(state.clone(), Input::PageLoaded).1, []);
    let (state, commands) = run(state, [bound("users", 2), Input::PageLoaded]);
    assert_eq!((commands, transition(state, Input::PageLoaded).1), (vec![], vec![]));
}

#[test]
fn an_answer_with_no_question_up_and_a_stray_stop_change_nothing() {
    let state = serving(false);
    assert_eq!(transition(state.clone(), Input::Answered(true)), (state.clone(), Vec::new()));
    assert_eq!(transition(state.clone(), Input::Stopped).0.phase, Phase::Serving);
    let switching = run(state, [chosen("users")]).0;
    assert_eq!(transition(switching.clone(), Input::Answered(true)), (switching, Vec::new()));
}

#[test]
fn updates_are_checked_only_while_serving() {
    assert_eq!(transition(serving(false), Input::CheckUpdates).1, [Command::CheckUpdates]);
    let quitting = run(serving(false), [Input::QuitRequested]).0;
    assert_eq!(transition(quitting, Input::CheckUpdates).1, []);
}

#[test]
fn a_link_with_a_view_shows_it_once_the_new_page_has_loaded() {
    let view = View::Run(7);
    let state = run(serving(false), [link("users", Some(view.clone())), Input::Stopped, bound("users", 2)]).0;
    let (state, commands) = transition(state, Input::PageLoaded);
    assert_eq!(commands, [Command::Navigate(view)]);
    assert_eq!(transition(state, Input::PageLoaded).1, []);
}

#[test]
fn a_view_for_a_project_that_cannot_be_served_is_dropped_with_it() {
    let state = run(serving(false), [link("users", Some(View::Client)), Input::Stopped]).0;
    let (state, commands) = transition(state, Input::Unbound(place("users")));
    assert_eq!(commands, [Command::Bind(place("shop"), Grant::any(Schedules::Run))]);
    let state = run(state, [bound("shop", 3)]).0;
    assert_eq!(transition(state, Input::PageLoaded).1, []);
}

#[test]
fn the_scratch_pad_is_served_like_a_project_but_never_listed_as_recent() {
    let (state, commands) = transition(
        Lifecycle::new(vec![path("users")], false),
        Input::Bound { project: Place::Scratchpad, generation: 1 },
    );
    assert_eq!(commands, [Command::Remember(vec![path("users")])]);
    let (state, commands) = transition(state, Input::Open(Request::scratchpad(None)));
    assert_eq!(commands, [Command::Show]);
    let (state, commands) = run(state, [chosen("shop"), Input::Stopped]);
    assert_eq!(commands, [Command::Runs(0), Command::Bind(place("shop"), Grant::any(Schedules::Run))]);
    let (state, commands) = run(state, [bound("shop", 2), Input::Open(Request::scratchpad(None)), Input::Stopped]);
    assert_eq!(commands, [Command::Runs(0), Command::Bind(Place::Scratchpad, Grant::any(Schedules::Run))]);
    let (_, commands) = transition(state, Input::Bound { project: Place::Scratchpad, generation: 3 });
    assert_eq!(commands, [Command::Load, Command::Remember(vec![path("shop"), path("users")])]);
}

#[test]
fn a_page_request_opens_its_view_once_the_place_has_loaded() {
    let page = View::Page("/client?import=scratchpad".to_owned());
    let asked = Input::Recent { index: 1, view: Some(page.clone()) };
    let state = run(serving(false), [asked, Input::Stopped, bound("users", 2)]).0;
    assert_eq!(transition(state, Input::PageLoaded).1, [Command::Navigate(page.clone())]);
    let scratchpad = Input::Open(Request::scratchpad(Some(page.clone())));
    let scratched = Input::Bound { project: Place::Scratchpad, generation: 2 };
    let state = run(serving(false), [scratchpad, Input::Stopped, scratched]).0;
    assert_eq!(transition(state, Input::PageLoaded).1, [Command::Navigate(page)]);
}

#[test]
fn a_scratch_pad_that_cannot_be_served_goes_back_to_the_project() {
    let state = run(serving(false), [Input::Open(Request::scratchpad(None)), Input::Stopped]).0;
    assert_eq!(
        transition(state, Input::Unbound(Place::Scratchpad)).1,
        [Command::Bind(place("shop"), Grant::any(Schedules::Run))]
    );
}

#[test]
fn a_view_for_the_open_project_waits_while_its_launch_page_signs_the_window_in() {
    let state = run(Lifecycle::new(Vec::new(), false), [bound("shop", 1)]).0;
    let (state, commands) = transition(state, link("shop", Some(View::Run(3))));
    assert_eq!(commands, [Command::Show], "no navigation before the launch page has loaded");
    let (state, commands) = transition(state, chosen("shop"));
    assert_eq!(commands, [Command::Show], "a request with no view keeps the one that waits");
    let (state, commands) = transition(state, Input::PageLoaded);
    assert_eq!(commands, [Command::Navigate(View::Run(3))]);
    assert_eq!(transition(state, link("shop", Some(View::Client))).1, [Command::Show, Command::Navigate(View::Client)]);
}

#[test]
fn a_request_that_waited_for_a_switch_to_its_own_project_shows_its_view_after_the_load() {
    let state = run(serving(false), [chosen("users"), link("users", Some(View::Run(5)))]).0;
    let (state, commands) = run(state, [Input::Stopped, bound("users", 2)]);
    assert_eq!(commands, [Command::Load, Command::Remember(vec![path("users"), path("shop")]), Command::Show]);
    assert_eq!(transition(state, Input::PageLoaded).1, [Command::Navigate(View::Run(5))]);
}

#[test]
fn a_quit_during_a_question_is_carried_out_once_it_is_answered() {
    let asking = run(serving(false), [link("stranger", None), Input::QuitRequested]).0;
    assert!(matches!(asking.phase, Phase::Asking(After::Open(_))));
    let (state, commands) = transition(asking.clone(), Input::Answered(true));
    assert_eq!((state.phase, commands), (Phase::Quitting, vec![Command::Stop]), "the link is not opened");
    let (state, commands) = transition(asking, Input::Answered(false));
    assert_eq!((state.phase, commands), (Phase::Quitting, vec![Command::Stop]));
    let switching = run(serving(false), [Input::RunStarted(1), chosen("users"), Input::QuitRequested]).0;
    let (state, commands) = transition(switching.clone(), Input::Answered(true));
    assert_eq!(
        (state.phase, commands),
        (Phase::Quitting, vec![Command::Stop]),
        "a yes to stopping counts for the quit"
    );
    let (state, commands) = transition(switching, Input::Answered(false));
    assert_eq!(commands, [Command::Show, Command::Ask(Question::StopRuns(1))], "the quit asks about its runs");
    assert_eq!(state.phase, Phase::Asking(After::Quit));
    let (state, commands) = transition(state, Input::QuitRequested);
    assert_eq!(commands, []);
    assert_eq!(transition(state, Input::Answered(false)).0.phase, Phase::Serving, "no to the quit keeps the app");
}

#[test]
fn a_project_first_opened_from_a_link_holds_its_schedules_until_the_person_opens_it() {
    let state = run(serving(false), [link("stranger", None), Input::Answered(true)]).0;
    let (state, commands) = transition(state, Input::Stopped);
    let confirmed = Grant { schedules: Schedules::Held, roots: Some(vec![path("stranger")]) };
    assert_eq!(commands, [Command::Runs(0), Command::Bind(place("stranger"), confirmed)]);
    let state = run(state, [bound("stranger", 2), Input::PageLoaded]).0;
    assert_eq!(transition(state.clone(), link("stranger", None)).1, [Command::Show], "a link does not release them");
    let (state, commands) = transition(state, chosen("stranger"));
    assert_eq!(commands, [Command::Stop], "the person's own open serves it again");
    let (state, commands) = transition(state, Input::Stopped);
    assert_eq!(commands, [Command::Runs(0), Command::Bind(place("stranger"), Grant::any(Schedules::Run))]);
    let state = run(state, [bound("stranger", 3), Input::PageLoaded]).0;
    assert_eq!(transition(state, chosen("stranger")).1, [Command::Show]);
}

#[test]
fn a_held_project_that_cannot_be_served_again_goes_back_holding_its_schedules() {
    let state = run(serving(false), [link("stranger", None), Input::Answered(true), Input::Stopped]).0;
    let state = run(state, [bound("stranger", 2), Input::PageLoaded, chosen("users"), Input::Stopped]).0;
    let (_, commands) = transition(state, Input::Unbound(place("users")));
    assert_eq!(commands, [Command::Bind(place("stranger"), Grant::any(Schedules::Held))]);
}

#[test]
fn a_link_holds_schedules_when_confirmed_or_for_a_held_project_and_the_person_never_does() {
    let held = [path("stranger")];
    let request = |name: &str, origin| Request { project: place(name), view: None, origin };
    assert_eq!(Schedules::of(&request("shop", Origin::Confirmed), &held), Schedules::Held);
    assert_eq!(Schedules::of(&request("stranger", Origin::Link), &held), Schedules::Held);
    assert_eq!(Schedules::of(&request("shop", Origin::Link), &held), Schedules::Run);
    assert_eq!(Schedules::of(&request("stranger", Origin::Chosen), &held), Schedules::Run);
    assert_eq!(Schedules::at(&place("stranger"), &held), Schedules::Held);
    assert_eq!(Schedules::at(&Place::Scratchpad, &held), Schedules::Run);
}

#[test]
fn a_held_project_is_remembered_and_a_later_link_for_it_binds_it_held_without_asking() {
    let state = run(serving(false), [link("stranger", None), Input::Answered(true), Input::Stopped]).0;
    let (state, commands) = transition(state, bound("stranger", 2));
    let remembered = Command::Remember(vec![path("stranger"), path("shop"), path("users")]);
    assert_eq!(commands, [Command::Load, remembered, Command::Hold(vec![path("stranger")])]);
    let state = run(state, [Input::PageLoaded, chosen("shop"), Input::Stopped, bound("shop", 3), Input::PageLoaded]).0;
    let (state, commands) = transition(state, link("stranger", None));
    assert_eq!(commands, [Command::Stop], "no question: it was opened before");
    let (state, commands) = transition(state, Input::Stopped);
    let roots = Some(vec![path("shop"), path("stranger"), path("users")]);
    assert_eq!(
        commands,
        [Command::Runs(0), Command::Bind(place("stranger"), Grant { schedules: Schedules::Held, roots })]
    );
    let state = run(state, [bound("stranger", 4), Input::PageLoaded, chosen("stranger"), Input::Stopped]).0;
    let (_, commands) = transition(state, bound("stranger", 5));
    let remembered = Command::Remember(vec![path("stranger"), path("shop"), path("users")]);
    assert_eq!(commands, [Command::Load, remembered, Command::Hold(Vec::new())], "opened by the person: held no more");
}

#[test]
fn the_first_place_is_held_when_the_state_file_holds_it() {
    let start = Lifecycle::new(vec![path("stranger")], false).holding(vec![path("stranger")], Schedules::Held);
    let state = run(start, [bound("stranger", 1), Input::PageLoaded]).0;
    assert_eq!(transition(state.clone(), link("stranger", None)).1, [Command::Show]);
    assert_eq!(transition(state, chosen("stranger")).1, [Command::Stop], "held: the person's open serves it again");
    let plain = run(Lifecycle::new(vec![path("shop")], false), [bound("shop", 1), Input::PageLoaded]).0;
    assert_eq!(transition(plain, chosen("shop")).1, [Command::Show]);
}

#[test]
fn a_held_project_that_falls_off_the_recent_list_is_held_no_more() {
    let recent: Vec<PathBuf> = (0..RECENT).map(|n| path(&format!("p{n}"))).collect();
    let start = Lifecycle::new(recent, false).holding(vec![path("p9")], Schedules::Run);
    let (_, commands) = transition(start, bound("fresh", 1));
    assert_eq!(commands.last(), Some(&Command::Hold(Vec::new())));
}

#[test]
fn keeping_unsaved_edits_calls_the_switch_or_the_quit_off() {
    let (state, commands) = run(serving(false), [chosen("users"), Input::Kept]);
    assert_eq!((state.phase.clone(), commands), (Phase::Serving, Vec::new()));
    assert_eq!(transition(state, chosen("users")).1, [Command::Stop], "it can be asked again");
    let (state, _) = run(serving(false), [Input::QuitRequested, Input::Kept]);
    assert_eq!(state.phase, Phase::Serving);
    let (state, _) = run(Lifecycle::new(Vec::new(), false), [Input::QuitRequested, Input::Kept]);
    assert_eq!(state.phase, Phase::Quitting, "nothing served yet: the quit stands");
}

#[test]
fn keeping_edits_after_a_quit_during_a_bind_shows_the_new_server_s_page() {
    let state = run(serving(false), [chosen("users"), Input::Stopped, Input::QuitRequested]).0;
    let (state, commands) = transition(state, bound("users", 2));
    assert_eq!(commands, [Command::Stop], "the bind under way stops once it is done");
    let (state, commands) = transition(state, Input::Kept);
    assert_eq!((state.phase.clone(), commands), (Phase::Serving, vec![Command::Load]));
    let (state, commands) = transition(state, Input::PageLoaded);
    assert_eq!(commands, []);
    assert_eq!(
        transition(state, link("users", Some(View::Client))).1,
        [Command::Show, Command::Navigate(View::Client)]
    );
}

#[test]
fn a_view_asked_for_before_a_question_never_shows_after_it() {
    let loading = || run(Lifecycle::new(Vec::new(), false), [bound("shop", 1), link("shop", Some(View::Run(3)))]).0;
    let (state, commands) = transition(loading(), link("stranger", None));
    assert_eq!(commands, [Command::Show, Command::Ask(Question::OpenUnknown(path("stranger")))]);
    let (state, commands) = transition(state, Input::Answered(false));
    assert_eq!(commands, []);
    assert_eq!(transition(state, Input::PageLoaded).1, [], "declined, the view does not show later");
    let state = run(loading(), [link("stranger", None), Input::PageLoaded]).0;
    let (state, commands) = transition(state, Input::Answered(false));
    assert_eq!(commands, [], "the page loaded while the question was up");
    assert_eq!(transition(state, Input::PageLoaded).1, []);
    let state = run(loading(), [Input::PageLoaded]).0;
    assert_eq!(transition(state, Input::PageLoaded).1, [], "shown once, when it loaded");
    assert_eq!(transition(loading(), Input::PageLoaded).1, [Command::Navigate(View::Run(3))]);
}

#[test]
fn a_link_inside_a_recent_project_opens_it_without_asking_and_never_holds_a_recent_one() {
    let inside = Place::Folder(path("users").join("services"));
    let request = |project: Place, origin| Input::Open(Request { project, view: None, origin });
    let (state, commands) = transition(serving(false), request(inside.clone(), Origin::Link));
    assert_eq!(commands, [Command::Stop], "inside a recent project, so known");
    let (state, commands) = transition(state, Input::Stopped);
    let roots = Some(vec![path("shop"), path("users")]);
    assert_eq!(commands, [Command::Runs(0), Command::Bind(inside, Grant { schedules: Schedules::Run, roots })]);
    let commands = transition(state, bound("users", 2)).1;
    assert!(!commands.iter().any(|command| matches!(command, Command::Hold(_))), "{commands:?}");
    let open = Place::Folder(path("shop").join("services"));
    let shown = transition(
        serving(false),
        Input::Open(Request { project: open, view: Some(View::Client), origin: Origin::Link }),
    );
    assert_eq!(shown.1, [Command::Stop], "inside the open project: it may be a project nested in it");
    let state = run(serving(false), [request(place("users"), Origin::Confirmed), Input::Stopped]).0;
    let commands = transition(state, bound("users", 2)).1;
    assert!(!commands.iter().any(|command| matches!(command, Command::Hold(_))), "recent and not held: {commands:?}");
    let held = [path("stranger")];
    assert_eq!(Schedules::at(&Place::Folder(path("stranger").join("api")), &held), Schedules::Held);
}

#[test]
fn a_link_to_a_project_nested_in_a_recent_one_serves_it_held_and_never_remembers_it() {
    let nested = path("users").join("vendor/lib");
    let (state, commands) = run(serving(false), [link_to(nested.join("api"), None), Input::Stopped]);
    let link = Grant { schedules: Schedules::Run, roots: Some(vec![path("shop"), path("users")]) };
    assert_eq!(commands, [Command::Runs(0), Command::Bind(Place::Folder(nested.join("api")), link)]);
    let (state, commands) = transition(state, Input::Bound { project: Place::Folder(nested.clone()), generation: 2 });
    assert_eq!(commands, [Command::Load, Command::Remember(vec![path("shop"), path("users")])], "nor held");
    assert_eq!(state.schedules.0, Schedules::Held);
    let state = run(state, [Input::PageLoaded]).0;
    assert_eq!(transition(state.clone(), link_to(nested.clone(), None)).1, [Command::Show], "a link keeps them held");
    let (state, commands) = run(state, [Input::Open(Request::chosen(nested.clone())), Input::Stopped]);
    let chosen = Command::Bind(Place::Folder(nested.clone()), Grant::any(Schedules::Run));
    assert_eq!(commands, [Command::Runs(0), chosen], "the person's own open releases them");
    let (state, commands) = transition(state, Input::Bound { project: Place::Folder(nested.clone()), generation: 3 });
    assert_eq!(commands, [Command::Load, Command::Remember(vec![nested, path("shop"), path("users")])]);
    assert_eq!(state.schedules.0, Schedules::Run);
}

#[test]
fn a_link_into_the_open_project_is_bound_and_a_project_nested_in_it_is_served_held() {
    let nested = path("shop").join("node_modules/kit");
    let (state, commands) = transition(serving(false), link_to(nested.join("api"), Some(View::Client)));
    assert_eq!(commands, [Command::Stop], "not a view of the open project");
    let state = run(state, [Input::Stopped]).0;
    let (state, commands) = transition(state, Input::Bound { project: Place::Folder(nested), generation: 2 });
    assert_eq!(commands, [Command::Load, Command::Remember(vec![path("shop"), path("users")])]);
    assert_eq!(state.schedules.0, Schedules::Held);
    assert_eq!(transition(state, Input::PageLoaded).1, [Command::Navigate(View::Client)]);
    let state = run(serving(false), [link_to(path("shop").join("services"), None), Input::Stopped]).0;
    let (state, commands) = transition(state, bound("shop", 2));
    assert_eq!(commands, [Command::Load, Command::Remember(vec![path("shop"), path("users")])]);
    assert_eq!(state.schedules.0, Schedules::Run, "the open project's own folder");
}

#[test]
fn a_confirmed_link_that_opens_a_folder_above_the_one_agreed_to_serves_it_held_unremembered() {
    let asked = path("stranger").join("api");
    let state = run(serving(false), [link_to(asked, None), Input::Answered(true), Input::Stopped]).0;
    let (state, commands) = transition(state, bound("stranger", 2));
    assert_eq!(commands, [Command::Load, Command::Remember(vec![path("shop"), path("users")])]);
    assert_eq!(state.schedules.0, Schedules::Held);
}

#[test]
fn a_grant_runs_the_schedules_asked_for_only_at_a_root_it_vouches_for() {
    let link = Grant { schedules: Schedules::Run, roots: Some(vec![path("users")]) };
    assert_eq!((link.at(&place("users")), link.vouches(&place("users"))), (Schedules::Run, true));
    assert_eq!((link.at(&place("lib")), link.vouches(&place("lib"))), (Schedules::Held, false));
    assert_eq!((link.at(&Place::Scratchpad), link.vouches(&Place::Scratchpad)), (Schedules::Run, true));
    assert_eq!(Grant::any(Schedules::Run).at(&place("lib")), Schedules::Run);
    assert_eq!(Grant::any(Schedules::Held).at(&place("users")), Schedules::Held);
    let request = |project, origin| Request { project, view: None, origin };
    let (held, recent) = ([path("users")], [path("users"), path("shop")]);
    let of = |project, origin| Grant::of(&request(project, origin), &held, &recent);
    assert_eq!(of(place("lib"), Origin::Chosen), Grant::any(Schedules::Run));
    let linked = Grant { schedules: Schedules::Held, roots: Some(recent.to_vec()) };
    assert_eq!(of(Place::Folder(path("users").join("api")), Origin::Link), linked);
    let confirmed = Grant { schedules: Schedules::Held, roots: Some(vec![path("lib")]) };
    assert_eq!(of(place("lib"), Origin::Confirmed), confirmed);
    let scratch = Grant { schedules: Schedules::Held, roots: Some(Vec::new()) };
    assert_eq!(of(Place::Scratchpad, Origin::Confirmed), scratch);
}

#[test]
fn a_root_served_held_unremembered_never_becomes_the_place_the_next_start_runs() {
    let link = Grant { schedules: Schedules::Run, roots: Some(vec![path("shop")]) };
    let nested = Place::Folder(path("shop").join("vendor/lib"));
    let kept = link.last(nested.clone(), Some(place("users")));
    assert_eq!(kept, Some(place("users")), "the last place stays as it was");
    let first = state::first(None, kept);
    assert_eq!(first, place("users"), "the next start opens the place before, not the held root");
    assert_eq!(state::first(None, link.last(nested.clone(), None)), Place::Scratchpad);
    assert_eq!(link.last(place("shop"), Some(place("users"))), Some(place("shop")));
    assert_eq!(link.last(Place::Scratchpad, None), Some(Place::Scratchpad));
    assert_eq!(Grant::any(Schedules::Held).last(nested.clone(), None), Some(nested));
}

#[test]
fn starting_on_a_folder_inside_a_held_project_runs_it_and_releases_the_root_served() {
    let api = Place::Folder(path("stranger").join("api"));
    let held = vec![path("stranger")];
    assert_eq!(Schedules::starting(&api, true, &held), Schedules::Run, "the person started it there");
    assert_eq!(Schedules::starting(&api, false, &held), Schedules::Held, "the last place, still held");
    assert_eq!(Schedules::starting(&place("shop"), false, &held), Schedules::Run);
    let first = Schedules::starting(&api, true, &held);
    let start = Lifecycle::new(vec![path("stranger")], false).holding(held, first);
    let (state, commands) = transition(start, bound("stranger", 1));
    assert_eq!(commands, [Command::Remember(vec![path("stranger")]), Command::Hold(Vec::new())]);
    assert_eq!(state.schedules.0, Schedules::Run);
}
