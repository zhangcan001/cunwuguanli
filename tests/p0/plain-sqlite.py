"""Check the closed native fixture with Python's independently linked plain SQLite."""
import sqlite3
import sys
from pathlib import Path

path = Path(sys.argv[1]).resolve(strict=True)
with sqlite3.connect(path.as_uri() + "?mode=ro", uri=True) as db:
    assert db.execute("PRAGMA cipher_version").fetchall() == []
    try:
        db.execute("SELECT name FROM sqlite_schema").fetchall()
    except sqlite3.DatabaseError as error:
        assert error.sqlite_errorcode == sqlite3.SQLITE_NOTADB, error
        print(f"plain SQLite {sqlite3.sqlite_version}: SQLITE_NOTADB reading encrypted fixture")
    else:
        raise AssertionError("plain SQLite could read the encrypted database")
