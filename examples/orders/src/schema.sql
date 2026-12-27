-- Executed in one transaction, under an application advisory lock.
CREATE TABLE IF NOT EXISTS shop_schema (
    id boolean PRIMARY KEY CHECK (id),
    version integer NOT NULL,
    scope text NOT NULL
);
