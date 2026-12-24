# Design

## What this project is
A small API gateway in Rust. It checks who is calling, limits how many requests
each client can make, and forwards each request to a healthy copy of the right
backend. The main backend is a library API for books, members and loans.

## What it won't do
- No user accounts or sign-up. Clients identify themselves with an API key or a JWT, chosen per route. API keys are listed in the config file.
- No web interface, apart from a Grafana dashboard.
- No streaming at first. Request bodies are read into memory, up to a size limit.
- No retries for POST, so a loan is never sent twice.

## Open questions
- When a book is deleted, what happens to its old, returned loans?
- If Redis is down, should the limiter let everything through or reject everything?
- Bad keys are rejected before the rate limiter. How do we slow down someone guessing keys?

## Decisions

**One error shape.** Every error response is a JSON like `{ "error": "no book with id 7"}`, including errors axum raises itself (bad JSON body, non-numeric id). Clients then need only one wat to read errors.

**Overdue loan.** An overdue loan is one that has surpassed the 15 day limit.

## Database

### Deleting books and members
Deleting a book or member archives it: `archived_at` is set and the row stays.
The API treats archived rows as gone. Deleting is refused while there is an
open loan; the Rust code checks this, not the database.

**Why:** loan history must survive and still show who borrowed what.

**Alternatives considered:**
- `CASCADE`: would delete the loan history.
- `SET NULL`: would keep the loan but lose who borrowed which book.

The foreign keys stay `ON DELETE RESTRICT`, as a safety net against a real
`DELETE` of a row that has loans.

**Trade-off:** every query for live books or members must filter on
`archived_at IS NULL`.

### Member emails
Emails are unique among live members, ignoring case. An archived member's
email can be used again.
