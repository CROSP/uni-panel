-- One row per scope: '' is global, 'work' an environment, 'work/pdfguru' a project.
CREATE TABLE IF NOT EXISTS scope_configs (
    scope      TEXT PRIMARY KEY NOT NULL,
    settings   TEXT NOT NULL,
    created_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP,
    updated_at DATETIME NOT NULL DEFAULT CURRENT_TIMESTAMP
);
