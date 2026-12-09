from vibranium import body, call, status, test, test_file, v

files = [
    (
        test_file("Waiting for a user")
        .tags("users")
        .tests(
            test("waitsForNewUser", "Polls until the new user can be read")
            .before(call("users#create"))
            .call("users#get")
            .poll(until=[status(200), body("id").equals(v("userId"))], every="500ms", timeout="10s")
            .expect(status(200)),
        ),
        "services/users/polling.vc.py",
    ),
]
