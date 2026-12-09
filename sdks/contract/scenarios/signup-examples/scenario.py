from vibranium import body, example, status, test, test_file

files = [
    (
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
            .examples(
                [{"body": {"name": "No Email"}}, {"body": {"name": "Number Email", "email": 42}}]
            )
            .call("users#create")
            .body(example("body"))
            .expect(status(400), body("error").contains("email")),
        ),
        "services/users/signup.vc.py",
    ),
]
