"""The builders write the site's example files byte for byte, as the TypeScript SDK does."""

from __future__ import annotations

from pathlib import Path

import pytest

from vibranium import (
    FileBuilder,
    api,
    api_file,
    body,
    call,
    cel,
    command,
    emit_yaml,
    example,
    fake,
    response,
    status,
    test,
    test_file,
    timing,
    v,
)
from vibranium._yamlload import load_yaml

EXAMPLES = Path(__file__).resolve().parents[3] / "site" / "src" / "examples"


def read(path: str) -> str:
    with (EXAMPLES / path).open(encoding="utf-8", newline="") as handle:
        return handle.read()


def emit(file: FileBuilder) -> str:
    return emit_yaml(file.build().tree)


users_api = (
    api_file("Users service")
    .base_url(f"{v('usersUrl')}")
    .apis(
        api("list", "List users").path("/users"),
        api("create", "Create a user")
        .post("/users")
        .vars(name=fake.person.full_name(), email=fake.internet.email())
        .body({"name": v("name"), "email": v("email")})
        .expect(status(201))
        .save(userId=response("body.id"))
        .cleanup("delete", userId=response("body.id")),
        api("get", "Get a user").get(f"/users/{v('userId')}"),
        api("delete", "Delete a user").delete(f"/users/{v('userId')}").expect(status(204, 404)),
    )
)

crud = (
    test_file("User accounts")
    .tags("users", "smoke")
    .before_all(command("vc demo start --port 7421 --detach"))
    .after_all(command("vc demo stop --port 7421"))
    .tests(
        test("listsUsers", "Lists users").call("users#list").expect(status(200)),
        test("createsUser", "Creates a user with the given email")
        .call("users#create")
        .vars(email="ada@example.com")
        .expect(body("email").equals("ada@example.com"), body("id").type("string")),
        test("getsCreatedUser", "Returns the user that was just created")
        .before(call("users#create"))
        .call("users#get")
        .expect(status(200), body("id").equals(v("userId")), timing("total").lt("500ms")),
        test("rejectsMissingEmail", "Rejects a user without an email")
        .call("users#create")
        .body({"name": "No Email"})
        .expect(status(400)),
    )
)

polling = (
    test_file("Waiting for a user")
    .tags("users")
    .tests(
        test("waitsForNewUser", "Polls until the new user can be read")
        .before(call("users#create"))
        .call("users#get")
        .poll(until=[status(200), body("id").equals(v("userId"))], every="500ms", timeout="10s")
        .expect(status(200)),
    )
)

signup = (
    test_file("Sign-up rules")
    .tags("users")
    .tests(
        test("createsUsersFromRows", "Creates a user for each row")
        .examples(
            [
                {"name": "Ada Lovelace", "email": "ada@example.com"},
                {"name": "Grace Hopper", "email": "grace@example.com"},
                {"name": "Alan Turing", "email": "alan@example.com"},
            ]
        )
        .call("users#create")
        .expect(body("name").equals(example("name")), body("email").equals(example("email"))),
        test("rejectsBadBodies", "Rejects bodies without a valid email")
        .examples([{"body": {"name": "No Email"}}, {"body": {"name": "Number Email", "email": 42}}])
        .call("users#create")
        .body(example("body"))
        .expect(status(400), body("error").contains("email")),
    )
)

echo_api = (
    api_file("Echo service")
    .base_url(f"{v('echoUrl')}")
    .apis(
        api("search", "Search, echoed back")
        .path("/echo")
        .query(q=v("term"), limit=v("limit"))
        .vars(limit=10)
        .expect(status(200)),
        api("whoAmI", "Show the request headers").path("/echo").auth("demoLogin"),
    )
)

search = (
    test_file("Search")
    .tags("search")
    .tests(
        test("echoesSearchTerm", "Sends each term as a query parameter")
        .examples([{"term": "shoes", "limit": 5}, {"term": "red hats", "limit": 20}])
        .call("echo#search")
        .expect(
            body("query").equals({"q": example("term"), "limit": example("limit").pipe("string")})
        ),
    )
)

auth = (
    test_file("Auth flow")
    .tags("auth")
    .tests(
        test("sendsBearerToken", "Sends the token the login flow saved")
        .call("echo#whoAmI")
        .expect(
            status(200),
            cel(
                "sends the bearer token",
                "response.body.headers.authorization == 'Bearer token-for-ada'",
            ),
        ),
        test("logsInAsAnotherUser", "Uses the same flow with other vars")
        .call("echo#whoAmI")
        .auth("demoLogin", {"username": "grace"})
        .expect(
            cel(
                "logs in as grace",
                "response.body.headers.authorization == 'Bearer token-for-grace'",
            )
        ),
    )
)


@pytest.mark.parametrize(
    ("path", "file"),
    [
        ("services/users/users.api.yaml", users_api),
        ("services/users/crud.test.yaml", crud),
        ("services/users/polling.test.yaml", polling),
        ("services/echo/echo.api.yaml", echo_api),
        ("services/echo/search.test.yaml", search),
        ("services/echo/auth.test.yaml", auth),
    ],
)
def test_writes_the_site_example_byte_for_byte(path: str, file: FileBuilder) -> None:
    assert emit(file) == read(path)


def test_writes_signup_as_the_same_tree() -> None:
    text = emit(signup)
    assert load_yaml(text) == load_yaml(read("services/users/signup.test.yaml"))
    assert "\n\n  - id: rejectsBadBodies\n" in text
