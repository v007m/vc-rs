from vibranium import body, call, command, status, test, test_file, timing, v

files = [
    (
        test_file("User accounts")
        .tags("users", "smoke")
        .before_all(command("vc demo start --port 7421 --detach"))
        .after_all(command("vc demo stop --port 7421"))
        .tests(
            test("listsUsers", "Lists users").call("users#list").expect(status(200)),
            test("createsUser", "Creates a user with the given email")
            .call("users#create")
            .vars({"email": "ada@example.com"})
            .expect(body("email").equals("ada@example.com"), body("id").type("string")),
            test("getsCreatedUser", "Returns the user that was just created")
            .before(call("users#create"))
            .call("users#get")
            .expect(status(200), body("id").equals(v("userId")), timing("total").lt("500ms")),
            test("rejectsMissingEmail", "Rejects a user without an email")
            .call("users#create")
            .body({"name": "No Email"})
            .expect(status(400)),
        ),
        "services/users/crud.vc.py",
    ),
]
