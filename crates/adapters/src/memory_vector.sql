CREATE EXTENSION IF NOT EXISTS vector;
CREATE TABLE IF NOT EXISTS memory_embedding (
    source_id text NOT NULL REFERENCES memory_source(id),
    model_hash text NOT NULL,
    embedding vector(1024) NOT NULL,
    PRIMARY KEY(source_id, model_hash)
);
-- An old deployment may already own this table with a different shape.
DO $$
BEGIN
    IF NOT EXISTS (
        SELECT FROM pg_attribute WHERE attrelid='memory_embedding'::regclass
        AND attname='embedding' AND atttypid='vector'::regtype AND atttypmod=1024
    ) THEN
        RAISE EXCEPTION 'incompatible vector dimension';
    END IF;
END
$$;
GRANT INSERT, SELECT ON memory_embedding TO arch_app;
