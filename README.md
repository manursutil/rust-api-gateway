# API Gateway

A small API gateway in Rust that checks who is calling, limits how many requests each client can make, and forwards each request to a healthy backend.

See [DESIGN.md](DESIGN.md) for the scope and open questions.

## Step 0: Setup

- A Cargo workspace with shared dependencies and `Cargo.lock` committed.
- CI that runs on every push.
- A design doc covering what the gateway does, what it won't do, and what's still undecided.
