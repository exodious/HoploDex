//! "Linked collection" (041): a collection with other linked copies of it, in
//! `<dir>/Linked/`, not in the recent list. It has been through a first
//! opening, a move, a copy leaving and a removal, has changes of its own not
//! yet sent or confirmed, and another copy's changes waiting in `Exchange/`.

use std::collections::BTreeMap;
use std::path::Path;

use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::db;
use hoplodex_lib::services::link::{self, Answer, Choice, Status};
use hoplodex_lib::services::machine_settings::MachineIdentity;
use rusqlite::Connection;

use super::{HANDGUN, RIFLE, base, must, passphrase};

/// The computers the other copies are on; none is this one.
fn elsewhere(n: u8) -> MachineIdentity {
    MachineIdentity { id: format!("{n}").repeat(32), display_name: "Another computer".into() }
}

fn open(path: &Path, machine: &MachineIdentity) -> Connection {
    must(
        db::open_database(path, &passphrase(), machine, false).map(db::Opened::expect_ready),
        "opening a linked copy",
    )
}

fn close(conn: Connection) {
    must(db::clear_open_marker(&conn), "closing a linked copy");
}

/// Accepts what is reported, takes what the others changed, and writes.
fn turn(conn: &Connection, folder: &Path) {
    must(link::compare(conn, folder), "comparing");
    for notice in must(link::notices(conn), "the reports") {
        if notice.needs_answer {
            must(link::answer(conn, folder, &notice.id, Answer::Accept), "accepting a copy");
        }
    }
    let choices: BTreeMap<String, Choice> = must(link::compare(conn, folder), "comparing")
        .changes
        .into_iter()
        .filter(|c| c.status == Status::Conflict)
        .map(|c| (c.key, Choice::Theirs))
        .collect();
    must(link::apply(conn, folder, &choices), "applying");
    must(link::write(conn, folder), "writing");
}

fn note(conn: &Connection, serial: &str, notes: &str) {
    must(
        conn.execute("UPDATE firearms SET notes = ?2 WHERE serial_number = ?1", [serial, notes]),
        "editing a linked copy",
    );
}

/// Seeds the collection at `path`, open on `here`, with its other copies and
/// exchange folder beside it.
pub fn seed(path: &Path, here: &MachineIdentity) {
    let dir = path.parent().expect("the linked collection is in a folder");
    let folder = dir.join("Exchange");
    must(std::fs::create_dir_all(&folder), "the exchange folder");
    let main = must(db::create_database(path, &passphrase(), here), "the linked collection");
    for input in [
        base("Ruger", "10/22", "LK-1", ".22 LR", RIFLE),
        base("CZ", "75 B", "LK-2", "9mm", HANDGUN),
    ] {
        must(firearm_ops::create_firearm(&main, &input, false, None), "a linked firearm");
    }

    let copy = |name: &str| {
        let at = dir.join("other-computers").join(name);
        must(std::fs::create_dir_all(&at), "another computer's folder");
        let at = at.join("Linked collection.hoplodex");
        must(
            link::make_copy(&main, here, &passphrase(), &at, &folder, "Desk computer", name),
            name,
        );
        at
    };
    let laptop_path = copy("Laptop");
    let cabin_path = copy("Cabin computer");
    let old_path = copy("Old desktop");
    let laptop = open(&laptop_path, &elsewhere(2));
    let cabin = open(&cabin_path, &elsewhere(3));
    let old = open(&old_path, &elsewhere(4));
    for _ in 0..2 {
        for conn in [&main, &laptop, &cabin, &old] {
            turn(conn, &folder);
        }
    }

    // A copy moves to a new computer, and another is unlinked.
    close(cabin);
    let moved = elsewhere(5);
    must(link::move_here(&cabin_path, &passphrase(), &moved), "moving a copy");
    let cabin = open(&cabin_path, &moved);
    turn(&cabin, &folder);
    turn(&main, &folder);
    must(link::unlink(&old, &folder), "unlinking a copy");
    turn(&main, &folder);

    // One is removed while a file it could read still waits, so the file is
    // written again without it.
    note(&main, "LK-1", "Zeroed at 25 yards");
    turn(&main, &folder);
    let cabin_id: String = must(
        main.query_row("SELECT copy_id FROM link_copy WHERE name = 'Cabin computer'", [], |r| {
            r.get(0)
        }),
        "the removed copy",
    );
    must(link::remove_copy(&main, &folder, &cabin_id), "removing a copy");

    // Waiting here: a change from the laptop. Not yet sent: one of its own.
    must(link::compare(&laptop, &folder), "comparing");
    for notice in must(link::notices(&laptop), "the reports") {
        if notice.needs_answer {
            must(link::answer(&laptop, &folder, &notice.id, Answer::Accept), "accepting");
        }
    }
    note(&laptop, "LK-2", "New grips fitted");
    must(link::write(&laptop, &folder), "writing");
    must(
        main.execute("UPDATE firearms SET finish = 'Cerakote' WHERE serial_number = 'LK-1'", []),
        "an unsent change",
    );
    for conn in [main, laptop, cabin, old] {
        close(conn);
    }
}
