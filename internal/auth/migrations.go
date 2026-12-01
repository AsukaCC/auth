package auth

import (
	"database/sql"
	_ "embed"
)

//go:embed schema/v2.sql
var schemaV2 string

//go:embed schema/v3.sql
var schemaV3 string

// Called while the exclusive data-directory lock is held. Version-0 installations
// have the same base tables as version 1. New tables and historical backfill are
// committed together, so an interrupted upgrade can safely be retried.
func migrate(db *sql.DB, version int) error {
	if version >= SchemaVersion {
		return nil
	}
	tx, err := db.Begin()
	if err != nil {
		return err
	}
	defer tx.Rollback()
	if version < 2 {
		_, err = tx.Exec(schemaV2)
		if err != nil {
			return err
		}
	}
	if version < 3 {
		_, err = tx.Exec(schemaV3)
		if err != nil {
			return err
		}
	}
	return tx.Commit()
}
