# API Gateway

**Current status:** the library API backend works with in-memory storage; the gateway itself is not built yet.

A small API gateway in Rust that checks who is calling, limits how many requests each client can make, and forwards each request to a healthy backend.

See [DESIGN.md](DESIGN.md) for the scope and open questions.

## Routes

- `GET /health`
- `GET, POST /books`
- `GET, PATCH, DELETE /books/{id}`
- `POST /members`
- `GET, DELETE /members/{id}`
- `GET /members/{id}/loans`
- `POST /loans`
- `POST /loans/{id}/return`

## How to run

```sh
cargo run
```

The server listens on port 3000. Set `PORT` to change it and `RUST_LOG` to change the log level.

## Run the tests

```sh
cargo test                 # unit, HTTP and race tests
bash scripts/check.sh      # everything: format, clippy, tests, curl smoke test, race loop
```

`check.sh` reformats the code if needed, and its curl test needs port 3000 free.
