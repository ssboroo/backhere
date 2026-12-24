"""Windows CI compatibility check with a disposable, isolated profile."""
import os
from pathlib import Path
import sys
import sqlite3
import json
sys.path.insert(0,str(Path(__file__).resolve().parents[1]/'desktop'))
from core import Store
from licensing import WindowsAnchors, device_id
from session_model import new_snapshot

folder=Path(os.environ['LOCALAPPDATA'])/'BackHere'
assert folder.parent==Path(os.environ['RUNNER_TEMP'])/'fresh-profile'
db=folder/'backhere.sqlite3'
if sys.argv[1]=='seed':
    store=Store(db)
    store.save(dict(title='Өмнөх ажил',target='https://example.org',note='Тест',position='5',project='BackHere'))
    store.set_setting('language','mn')
    store.sessions.save(new_snapshot('Шалгалт',[]))
    store.close()
elif sys.argv[1]=='check':
    with sqlite3.connect(db) as conn:
        assert conn.execute('PRAGMA integrity_check').fetchone()[0]=='ok'
        assert conn.execute('SELECT title FROM spots').fetchone()[0]=='Өмнөх ажил'
        assert conn.execute('SELECT name FROM sessions').fetchone()[0]=='Шалгалт'
    assert list((folder/'backups').glob('native-*.sqlite3'))
    states=WindowsAnchors(folder).read()
    assert len(states)==2 and all(s['device']==device_id() for s in states)
    print('Legacy database and DPAPI anchors verified')
