CREATE TABLE IF NOT EXISTS oauth_identities (
 provider TEXT NOT NULL, subject TEXT NOT NULL, user_id TEXT NOT NULL REFERENCES users(id),
 email TEXT NOT NULL, created_at INTEGER NOT NULL, binding_id TEXT NOT NULL UNIQUE,
 PRIMARY KEY(provider,subject), UNIQUE(user_id,provider)
);
CREATE TABLE IF NOT EXISTS oauth_flows (
 hash TEXT PRIMARY KEY, provider TEXT NOT NULL, phase TEXT NOT NULL,
 browser_hash TEXT NOT NULL, payload TEXT NOT NULL, expires_at INTEGER NOT NULL,
 attempts INTEGER NOT NULL DEFAULT 0
);
CREATE INDEX IF NOT EXISTS oauth_flow_expiry ON oauth_flows(expires_at);
CREATE TABLE IF NOT EXISTS application_oauth (
 app_id TEXT PRIMARY KEY REFERENCES applications(id), redirect_uris TEXT NOT NULL DEFAULT '[]'
);
PRAGMA user_version=3;
