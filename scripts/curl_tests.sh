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

populate_library() {
    check "populate: Master and Margarita"  201 POST /books '{"isbn":9788420666334,"title":"Master and Margarita","author":"Mikhail Bulgakov","language":"Russian","page_count":528,"publisher":"Penguin Classics","genre":"science-fiction"}'
    check "populate: Crime and Punishment"  201 POST /books '{"isbn":9780140449136,"title":"Crime and Punishment","author":"Fyodor Dostoevsky","language":"Russian","page_count":671,"publisher":"Penguin Classics","genre":"mystery"}'
    check "populate: Cien años de soledad"  201 POST /books '{"isbn":9780307474728,"title":"Cien años de soledad","author":"Gabriel García Márquez","language":"Spanish","page_count":496,"publisher":"Vintage Español","genre":"fantasy"}'
    check "populate: The Apple in the Dark" 201 POST /books '{"isbn":9780811226752,"title":"The Apple in the Dark","author":"Clarice Lispector","language":"Portuguese","page_count":384,"publisher":"New Directions","genre":"mystery"}'
    check "populate: Anna Karenina"         201 POST /books '{"isbn":9780143035008,"title":"Anna Karenina","author":"Leo Tolstoy","language":"Russian","page_count":864,"publisher":"Penguin Classics","genre":"romance"}'
}

# usage: check_books NAME EXPECTED_TOTAL PATH [EXPECTED_ON_PAGE]
# set VERBOSE=1 to print the JSON of every response
check_books() {
  local name=$1 total=$2 path=$3 on_page=${4-$2}
  local expected="$total total, $on_page on page"
  local body actual
  body=$(curl -s "$base$path")
  actual=$(jq -r '"\(.total) total, \(.books | length) on page"' <<< "$body" 2>/dev/null)

  if [[ $actual == "$expected" ]]; then
    echo "PASS  $name ($actual)"
    pass=$((pass + 1))
  else
    echo "FAIL  $name: expected $expected, got ${actual:-invalid JSON}"
    echo "      GET $path"
    [[ -n ${VERBOSE-} ]] || echo "      body: $body"
    fail=$((fail + 1))
  fi

  if [[ -n ${VERBOSE-} ]]; then
    # pretty-print, or show the raw body if it isn't valid JSON
    { jq . <<< "$body" 2>/dev/null || echo "$body"; } | sed 's/^/      /'
  fi
}

dune='{"isbn":9780441172719,"title":"Dune","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'
emma='{"isbn":9780141439587,"title":"Emma","author":"Jane Austen","language":"English","page_count":474,"publisher":"penguin","genre":"romance"}'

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
check "invalid genre"    422 POST /books '{"isbn":9780441172719,"title":"Dune","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"cooking"}'
check "empty title"      422 POST /books '{"isbn":9780441172719,"title":"  ","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'
check "zero pages"       422 POST /books '{"isbn":9780441172719,"title":"Dune","author":"Frank Herbert","language":"English","page_count":0,"publisher":"hachette","genre":"science-fiction"}'
check "missing author"   422 POST /books '{"isbn":9780441172719,"title":"Dune","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'
check "malformed JSON"   400 POST /books '{"isbn":'

# invalid ISBNs
check "missing isbn"     422 POST /books '{"title":"Dune","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'
check "bad check digit"  422 POST /books '{"isbn":9780441172718,"title":"Dune","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'
check "isbn too short"   422 POST /books '{"isbn":978044117271,"title":"Dune","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'
check "isbn as string"   422 POST /books '{"isbn":"9780441172719","title":"Dune","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'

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

# members
ana='{"email":"ana@example.com","name":"Ana"}'
luis='{"email":"luis@example.com","name":"Luis"}'

check "add a member"            201 POST /members "$ana"
check "get member back"         200 GET  /members/1
check "missing member"          404 GET  /members/9999
check "non-numeric member id"   400 GET  /members/abc

# invalid member payloads
check "empty email"             422 POST /members '{"email":"  ","name":"Ana"}'
check "empty name"              422 POST /members '{"email":"new@example.com","name":""}'
check "missing email"           422 POST /members '{"name":"Ana"}'
check "missing name"            422 POST /members '{"email":"new@example.com"}'
check "malformed member JSON"   400 POST /members '{"email":'

# duplicate emails
check "duplicate email"         409 POST /members "$ana"
check "duplicate, other case"   409 POST /members '{"email":"ANA@Example.com","name":"Other Ana"}'
check "duplicate, with spaces"  409 POST /members '{"email":" ana@example.com ","name":"Other Ana"}'

check "add second member"       201 POST /members "$luis"
check "get second member"       200 GET  /members/2

# delete member
check "delete member"           200 DELETE /members/2

# methods with no route yet
check "list members"            405 GET    /members

# loans
check "borrow a book"           201 POST /loans '{"book_id":2,"member_id":1}'
check "list member loans"       200 GET  /members/1/loans
check "return a book"           200 POST /loans/1/return

# filters
populate_library

# author filter
check_books "no filter"               6 "/books"
check_books "filter by author"        1 "/books?author=Mikhail%20Bulgakov"
check_books "author, other case"      1 "/books?author=mikhail%20BULGAKOV"
check_books "author, accents"         1 "/books?author=GABRIEL%20GARC%C3%8DA%20M%C3%81RQUEZ"
check_books "unknown author"          0 "/books?author=Nobody"

# available filter (book 3 is Master and Margarita)
check       "borrow book 3"           201 POST /loans '{"book_id":3,"member_id":1}'
check_books "available books"         5 "/books?available=true"
check_books "borrowed books"          1 "/books?available=false"
check_books "author and borrowed"     1 "/books?author=Mikhail%20Bulgakov&available=false"
check_books "author and available"    0 "/books?author=Mikhail%20Bulgakov&available=true"
check       "return book 3"           200 POST /loans/2/return
check_books "none borrowed"           0 "/books?available=false"
check       "invalid available"       400 GET "/books?available=maybe"

# pagination
check_books "first page"              6 "/books?per_page=4" 4
check_books "second page"             6 "/books?page=2&per_page=4" 2
check_books "page past the end"       6 "/books?page=99" 0
check_books "page 0 becomes 1"        6 "/books?page=0" 6
check_books "per_page 0 becomes 1"    6 "/books?per_page=0" 1
check       "non-numeric page"        400 GET "/books?page=abc"

echo
echo "$pass passed, $fail failed"
[[ $fail -eq 0 ]]
