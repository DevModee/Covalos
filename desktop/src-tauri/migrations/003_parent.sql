-- The conversation a branch comes from. It may be gone: then the branch stands on its own.
ALTER TABLE thread ADD COLUMN parent TEXT;
