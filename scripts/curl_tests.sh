#!/usr/bin/env bash
# Shell script to test the library api

# health
curl -i localhost:3000/health

# add a book
curl -i localhost:3000/books \
  -H 'Content-Type: application/json' \
  -d '{"title":"Dune","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"science-fiction"}'

# get it back
curl -i localhost:3000/books/1

# missing book (404)
curl -i localhost:3000/books/9999

# invalid genre (422)
curl -i localhost:3000/books \
  -H 'Content-Type: application/json' \
  -d '{"title":"Dune","author":"Frank Herbert","language":"English","page_count":412,"publisher":"hachette","genre":"cooking"}'
