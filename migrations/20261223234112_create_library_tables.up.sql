-- Add up migration script here

CREATE TABLE books (
    id         BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    isbn       BIGINT NOT NULL,
    title      TEXT   NOT NULL,
    author     TEXT   NOT NULL,
    language   TEXT   NOT NULL,
    page_count BIGINT NOT NULL CHECK (page_count > 0),
    publisher  TEXT   NOT NULL,
    genre      TEXT   NOT NULL
);

CREATE TABLE members (
    id      BIGINT          GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    email   VARCHAR(100)    UNIQUE NOT NULL,
    name    VARCHAR(100)    NOT NULL
);

CREATE TABLE loans (
    id          BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    book_id     BIGINT NOT NULL REFERENCES books (id) ON DELETE RESTRICT,
    member_id   BIGINT NOT NULL REFERENCES members (id) ON DELETE RESTRICT,
    lent_date   DATE   NOT NULL,
    returned_on DATE   NULL
);

CREATE UNIQUE INDEX loans_one_active_per_book
    ON loans (book_id) WHERE returned_on IS NULL;
