//! The answers `vc mock` makes itself, not from an api: no route (D994), a refused request
//! (V5137, D997), a missing or duplicate CRUD item (D998), an injected fault (D999) and an
//! unreachable recording target (V5138, D1000).

use bytes::Bytes;
use http::{HeaderValue, Response, StatusCode, header};
use serde_json::{Value, json};

/// A JSON response with `status`; a status outside 100 to 999 is answered as 500.
pub fn json(status: u16, body: &Value) -> Response<Bytes> {
    let mut response = Response::new(Bytes::from(body.to_string()));
    *response.status_mut() = StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    response.headers_mut().insert(header::CONTENT_TYPE, HeaderValue::from_static("application/json"));
    response
}

/// The 404 for a request no route matches, naming its method and path.
pub fn no_route(method: &str, path: &str) -> Response<Bytes> {
    let message = format!("vc mock: no api matches {method} {path}");
    json(404, &json!({"code": "notFound", "message": message, "method": method, "path": path}))
}

/// The 404 for an id the CRUD store does not hold (D998).
pub fn no_item(id: &str) -> Response<Bytes> {
    json(404, &json!({"code": "notFound", "message": format!("vc mock: no item `{id}`")}))
}

/// The 409 for a create whose id the CRUD store already holds (D998).
pub fn taken(id: &str) -> Response<Bytes> {
    json(409, &json!({"code": "conflict", "message": format!("vc mock: an item `{id}` already exists")}))
}

/// The 400 for a request that does not fit its api: each problem a path and a reason, with
/// none of the values sent (D997).
pub fn refused(problems: &[(String, String)]) -> Response<Bytes> {
    let listed: Vec<Value> = problems.iter().map(|(path, reason)| json!({"path": path, "reason": reason})).collect();
    let message = "the request does not fit its api";
    json(400, &json!({"code": "V5137", "message": message, "problems": listed}))
}

/// An injected fault with `status` (D999).
pub fn fault(status: u16) -> Response<Bytes> {
    json(status, &json!({"code": "fault", "message": "vc mock: injected fault"}))
}

/// The 502 for a recording target that cannot be reached (D1000).
pub fn unreachable(reason: &str) -> Response<Bytes> {
    let message = format!("vc mock: the recording target cannot be reached: {reason}");
    json(502, &json!({"code": "V5138", "message": message}))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{fault, no_route, refused, taken, unreachable};

    fn body(response: &http::Response<bytes::Bytes>) -> Value {
        serde_json::from_slice(response.body()).unwrap()
    }

    #[test]
    fn a_request_no_route_matches_is_a_json_404_naming_its_method_and_path() {
        let response = no_route("GET", "/nope");
        assert_eq!(response.status(), 404);
        assert_eq!(response.headers()["content-type"], "application/json");
        assert_eq!(body(&response)["message"], "vc mock: no api matches GET /nope");
    }

    #[test]
    fn a_refusal_lists_paths_and_reasons_under_v5137() {
        let response = refused(&[("body.email".to_owned(), "is missing".to_owned())]);
        assert_eq!(response.status(), 400);
        assert_eq!(body(&response)["code"], "V5137");
        assert_eq!(body(&response)["problems"], json!([{"path": "body.email", "reason": "is missing"}]));
    }

    #[test]
    fn a_duplicate_id_is_a_409_naming_it() {
        let response = taken("2");
        assert_eq!(response.status(), 409);
        assert_eq!(body(&response)["message"], "vc mock: an item `2` already exists");
    }

    #[test]
    fn a_fault_and_an_unreachable_target_say_what_they_are() {
        assert_eq!(fault(503).status(), 503);
        assert_eq!(body(&fault(503))["code"], "fault");
        let response = unreachable("connection refused");
        assert_eq!((response.status().as_u16(), body(&response)["code"].clone()), (502, json!("V5138")));
    }
}
