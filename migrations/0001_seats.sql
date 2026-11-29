CREATE TABLE seats (
    id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
    event_id BIGINT NOT NULL,
    label TEXT NOT NULL,
    sector TEXT,
    status TEXT NOT NULL DEFAULT 'FREE' CHECK (status IN ('FREE', 'HELD', 'SOLD')),
    version BIGINT NOT NULL DEFAULT 0,
    amount NUMERIC(12,2) NOT NULL,
    currency TEXT NOT NULL CHECK (currency ~ '^[A-Z]{3}$'),
    
    UNIQUE (event_id, label)
);

