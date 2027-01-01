#!/usr/bin/env bash
# This is a smoke test.
# The full cases live in crates/library-api/tests/http.rs

base=${BASE_URL:-localhost:3000}
pass=0
fail=0

# usage: check NAME EXPECTED_STATUS METHOD PATH [PAYLOAD]
check() {
  local name=$1 expected=$2 method=$3 path=$4 payload=${5-}
  local args=(-s -X "$method" -w '\n%{http_code}')
  local response status

  if [[ -n $payload ]]; then
    args+=(-H 'Content-Type: application/json' -d "$payload")
  fi

  response=$(curl "${args[@]}" "$base$path")
  status=${response##*$'\n'}   # last line: the status code
  body=${response%$'\n'*}      # everything before it: the body

  if [[ $status == "$expected" ]]; then
    echo "PASS  $name ($status)"
    pass=$((pass + 1))
  else
    echo "FAIL  $name: expected $expected, got $status"
    echo "      $method $path"
    echo "      body: $body"
    fail=$((fail + 1))
  fi
}

dune='{"isbn":9780441172719,"title":"Dune","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'

# Start the API with cargo run

# The API reads DATABASE_URL from the environment, not from .env
if [[ -f .env ]]; then
  set -a
  source .env
  set +a
fi

cargo build || exit 1

cargo run -p library-api --bin library-api > server.log 2>&1 &
server_pid=$!

trap 'kill "$server_pid" 2>/dev/null' EXIT

ready=0
for _ in {1..50}; do
  if ! kill -0 "$server_pid" 2>/dev/null; then
    break   # the server process died
  fi
  if curl -s -o /dev/null "$base/health"; then
    ready=1
    break
  fi
  sleep 0.2
done

if [[ $ready -ne 1 ]]; then
  echo "Server did not start:"
  cat server.log
  exit 1
fi

# Run the tests

check "health"       200 GET  /health
check "add a book"   201 POST /books "$dune"
id=${body//[^0-9]/}
check "get it back"  200 GET  "/books/$id"

echo
echo "$pass passed, $fail failed"
[[ $fail -eq 0 ]]
