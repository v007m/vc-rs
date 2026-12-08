use vc_model::{Method, Program};

use super::{Piece, Route, Routes};
use crate::mock_fixture::{api, program};

const USERS: &str = "baseUrl: ${var.baseUrl}
vars: {userId: 1, otherId: 2, day: mon}
apis:
  - id: list
    path: /users
  - id: me
    path: /users/me
  - id: get
    path: /users/${var.userId}
  - id: create
    method: POST
    path: /users
  - id: again
    path: /users/${var.otherId}
  - id: based
    path: ${var.baseUrl}/based/${var.userId}?full=true
  - id: absolute
    path: https://api.example.com/v1/items
  - id: mixed
    path: /files/report-${var.day}.csv
";

fn routes(program: &Program, ids: &[&str]) -> Routes {
    Routes::new(ids.iter().map(|id| Route::of(api(program, id))).collect())
}

fn found(routes: &Routes, program: &Program, method: Method, path: &str) -> Option<(String, Vec<String>)> {
    let (route, taken) = routes.find(method, path)?;
    Some((program.str(route.api.sym()).unwrap().to_owned(), taken))
}

#[test]
fn a_var_segment_matches_any_one_segment_and_shows_as_the_var() {
    let program = program(USERS, &[]);
    let routes = routes(&program, &["users#get"]);
    assert_eq!(routes.all()[0].shape(), "/users/${var.userId}");
    assert_eq!(found(&routes, &program, Method::Get, "/users/42"), Some(("users#get".into(), vec!["42".into()])));
    assert_eq!(found(&routes, &program, Method::Get, "/users/42/posts"), None);
    assert_eq!(found(&routes, &program, Method::Get, "/users"), None);
}

#[test]
fn more_literal_segments_win_whatever_the_order() {
    let program = program(USERS, &[]);
    let routes = routes(&program, &["users#get", "users#me", "users#list"]);
    assert_eq!(found(&routes, &program, Method::Get, "/users/me"), Some(("users#me".into(), vec![])));
    assert_eq!(found(&routes, &program, Method::Get, "/users/7").unwrap().0, "users#get");
    assert_eq!(found(&routes, &program, Method::Get, "/users/").unwrap().0, "users#list");
}

#[test]
fn the_method_must_match_too() {
    let program = program(USERS, &[]);
    let routes = routes(&program, &["users#list", "users#create"]);
    assert_eq!(found(&routes, &program, Method::Post, "/users").unwrap().0, "users#create");
    assert_eq!(found(&routes, &program, Method::Delete, "/users"), None);
}

#[test]
fn an_earlier_route_of_the_same_shape_shadows_a_later_one_and_wins() {
    let program = program(USERS, &[]);
    let routes = routes(&program, &["users#get", "users#again", "users#me"]);
    assert_eq!(found(&routes, &program, Method::Get, "/users/3").unwrap().0, "users#get");
    let shadow = routes.shadowed_by(1).and_then(|id| program.str(id.sym()));
    assert_eq!(shadow, Some("users#get"));
    assert_eq!(routes.shadowed_by(2), None);
    assert_eq!(routes.shadowed_by(0), None);
}

#[test]
fn a_base_url_in_the_path_a_whole_url_and_the_query_are_left_out() {
    let program = program(USERS, &[]);
    let based = Route::of(api(&program, "users#based"));
    assert_eq!(based.shape(), "/based/${var.userId}");
    let absolute = Route::of(api(&program, "users#absolute"));
    assert_eq!(absolute.pieces, [Piece::Literal("v1".into()), Piece::Literal("items".into())]);
}

#[test]
fn a_segment_that_mixes_text_and_a_reference_matches_any_segment() {
    let program = program(USERS, &[]);
    let routes = routes(&program, &["users#mixed"]);
    assert_eq!(routes.all()[0].shape(), "/files/${…}");
    assert_eq!(found(&routes, &program, Method::Get, "/files/x.csv").unwrap().1, ["x.csv"]);
}
