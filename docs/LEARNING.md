# Learning Rust with Molina

A guided tour. Read the files in this order. Each one adds one idea.

| Order | File | Rust idea you will meet |
| --- | --- | --- |
| 1 | `src/sessions.rs` (`day_number`, `streak`) | Functions, `let`, loops, `if`, tests |
| 2 | `src/sources.rs` | `struct` (your own data type), `String`, `Option` ("maybe a value") |
| 3 | `src/db.rs` | Talking to a database, `Result` ("worked or failed") and `?` |
| 4 | `src/progress.rs` | SQL "upsert", `Option` returned from the database |
| 5 | `src/assignments.rs` | `const` lists, `match`, building text with `format!` |
| 6 | `src/reviewer.rs` | Running other programs, early `return` |
| 7 | `src/hub.rs` | `Rc` (shared ownership), `RefCell`, closures |
| 8 | `src/ui/` | Building a window with GTK, button click handlers |

## Words you will see a lot

- `fn` starts a function. `->` says what it gives back.
- `let` makes a variable. `let mut` makes one you can change.
- `&` means "borrow": look at the value without taking it.
- `Option<T>` is `Some(value)` or `None`.
- `Result<T, E>` is `Ok(value)` or `Err(error)`.
- `?` means "if this failed, stop and pass the error up".
- `#[test]` marks a test. Run all tests with `cargo test`.
- `move ||` is a closure (a small function you can pass around) that takes its variables with it.

## Try this

1. In `sessions.rs`, change the streak rule so you need 2 days in a row, then run `cargo test` and see which test fails.
2. In `assignments.rs`, add a fifth Python project to the `PYTHON` list.
3. In `ui/window.rs`, change the window title.
