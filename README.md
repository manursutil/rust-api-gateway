# API Gateway

**Current status:** the library API backend stores its data in Postgres. The gateway itself is not built yet.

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

## Rate limit

Each client IP can make 60 requests per 60 seconds, counted together across all limited routes. The window is fixed. It starts with the client's first request and resets 60 seconds later.

Over the limit, the server answers `429 Too Many Requests` with a `Retry-After` header (whole seconds until the window resets, rounded up) and this body:

```json
{"error":"too many requests"}
```

`GET /health` and unknown paths (404) are not limited.

## How to run

You need Rust and Docker. Create a `.env` file in the repo root:

```sh
POSTGRES_USER=library
POSTGRES_PASSWORD=change-me
POSTGRES_DB=library
DATABASE_URL=postgres://library:change-me@localhost:5432/library
```

Then start the database and the server:

```sh
docker compose up -d --wait   # start Postgres
set -a; source .env; set +a   # export the variables; cargo run does not read .env
cargo run
```

The server applies pending migrations at startup. It listens on port 3000. Set `PORT` to change it and `RUST_LOG` to change the log level.

## Run the tests

The tests need the database running and `DATABASE_URL` set, as above.

```sh
cargo test                 # unit, HTTP and race tests
bash scripts/check.sh      # everything: format, clippy, tests, curl smoke test, race loop
```

`check.sh` reformats the code if needed, and its curl test needs port 3000 free.
