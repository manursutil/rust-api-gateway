#!/usr/bin/env bash
# Shell script to test the library api

base=${BASE_URL:-localhost:3000}
pass=0
fail=0

# usage: check NAME EXPECTED_STATUS METHOD PATH [PAYLOAD]
check() {
  local name=$1 expected=$2 method=$3 path=$4 payload=${5-}
  local args=(-s -X "$method" -w '\n%{http_code}')
  local response status body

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

dune='{"title":"Dune","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'
emma='{"title":"Emma","author":"Jane Austen","language":"English","page_count":474,"publisher":"penguin","genre":"romance"}'

# Start the API with cargo run

cargo build || exit 1

cargo run > server.log 2>&1 &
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

check "health"           200 GET  /health
check "add a book"       201 POST /books "$dune"
check "get it back"      200 GET  /books/1
check "missing book"     404 GET  /books/9999
check "non-numeric id"   400 GET  /books/abc

# invalid payloads
check "invalid genre"    422 POST /books '{"title":"Dune","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"cooking"}'
check "empty title"      422 POST /books '{"title":"  ","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'
check "zero pages"       422 POST /books '{"title":"Dune","author":"Frank Herbert","language":"English","page_count":0,"publisher":"hachette","genre":"science-fiction"}'
check "missing author"   422 POST /books '{"title":"Dune","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'
check "malformed JSON"   400 POST /books '{"title":'

check "add second book"  201 POST /books "$emma"
check "list all books"   200 GET  /books

# updates
check "update fields"         200 PATCH /books/1 '{"page_count":500,"publisher":"ace"}'
check "get updated book"      200 GET   /books/1
check "empty patch"           200 PATCH /books/1 '{}'
check "patch empty title"     422 PATCH /books/1 '{"title":""}'
check "patch zero pages"      422 PATCH /books/1 '{"page_count":0}'
check "patch invalid genre"   422 PATCH /books/1 '{"genre":"cooking"}'
check "patch missing book"    404 PATCH /books/9999 '{"title":"Nope"}'

# deletes
check "delete a book"         200 DELETE /books/1
check "deleted book is gone"  404 GET    /books/1
check "delete it again"       404 DELETE /books/1
check "list remaining books"  200 GET    /books

echo
echo "$pass passed, $fail failed"
[[ $fail -eq 0 ]]
