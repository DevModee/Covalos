-- A task the person already dealt with. It leaves the list until it runs again.
ALTER TABLE thread ADD COLUMN settled INTEGER NOT NULL DEFAULT 0 CHECK (settled IN (0, 1));
