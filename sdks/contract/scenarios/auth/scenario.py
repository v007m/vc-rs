from vibranium import cel, status, test, test_file

files = [
    (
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
                ),
            ),
        ),
        "services/echo/auth.vc.py",
    ),
]
