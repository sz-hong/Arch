DO $$
BEGIN
    IF (SELECT version FROM shop_schema) = 0 THEN
        CREATE TABLE shop_order (
            id bigint GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
            buyer text NOT NULL,
            nonce text NOT NULL,
            cart jsonb NOT NULL,
            items jsonb NOT NULL,
            total integer NOT NULL CHECK (total > 0),
            state text NOT NULL DEFAULT 'pending'
                CHECK (state IN ('pending','preparing','ready','completed','cancelled')),
            created_at timestamptz NOT NULL DEFAULT now(),
            UNIQUE (buyer,nonce)
        );
        CREATE INDEX shop_buyer_orders ON shop_order (buyer,id DESC);
        UPDATE shop_schema SET version=1;
    END IF;
    IF (SELECT version FROM shop_schema) = 1 THEN
        ALTER TABLE shop_order ADD COLUMN revision integer NOT NULL DEFAULT 1;
        CREATE TABLE shop_history (
            order_id bigint REFERENCES shop_order(id),
            revision integer NOT NULL,
            actor text NOT NULL,
            state text NOT NULL,
            at timestamptz NOT NULL DEFAULT now(),
            PRIMARY KEY(order_id,revision)
        );
        INSERT INTO shop_history SELECT id,1,buyer,state,created_at FROM shop_order;
        UPDATE shop_schema SET version=2;
    END IF;
END $$;
