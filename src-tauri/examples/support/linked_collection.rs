//! "Linked collection" (041): a collection with other linked copies of it, in
//! `<dir>/Linked/`, not in the recent list. It has been through a first
//! opening, a move, a copy leaving and a removal, has changes of its own not
//! yet sent or confirmed, and another copy's changes waiting in `Exchange/`
//! (042): a report of a new copy to answer, one conflict among the changes, a
//! copy put back as it was so *Linked copies* lists a problem, and a copy that
//! belongs to another computer, which opens here only by being moved.

use std::collections::BTreeMap;
use std::path::Path;

use hoplodex_lib::commands::documents::ops as documents;
use hoplodex_lib::commands::firearms::ops as firearm_ops;
use hoplodex_lib::db;
use hoplodex_lib::models::record::RecordRef;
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
/// Returns the collection's database id and its exchange folder, for the recent list.
pub fn seed(path: &Path, here: &MachineIdentity) -> (String, std::path::PathBuf) {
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

    // Its saved content hash is made as the copies are (042 SC-007).
    must(
        documents::add_document(&main, RecordRef::Firearm(1), b"Receipt\n", "receipt.txt"),
        "a linked document",
    );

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

    // A copy put back as it was (042 quickstart M6): its file numbers go
    // backwards, which *Linked copies* lists as a problem.
    let workshop_path = copy("Workshop PC");
    let workshop = open(&workshop_path, &elsewhere(6));
    for _ in 0..2 {
        for conn in [&main, &laptop, &workshop] {
            turn(conn, &folder);
        }
    }
    close(workshop);
    let as_it_was = must(std::fs::read(&workshop_path), "the copy as it was");
    let workshop = open(&workshop_path, &elsewhere(6));
    note(&workshop, "LK-1", "Newer");
    for conn in [&workshop, &main, &laptop, &workshop] {
        turn(conn, &folder);
    }
    close(workshop);
    must(std::fs::write(&workshop_path, as_it_was), "putting the copy back");
    let workshop = open(&workshop_path, &elsewhere(6));
    note(&workshop, "LK-1", "Older again");
    must(link::write(&workshop, &folder), "writing");

    // Waiting here: a report of a new copy and a change from the laptop, which
    // conflicts with one of this copy's own, not yet sent.
    turn(&laptop, &folder);
    let garage = dir.join("other-computers").join("Garage laptop");
    must(std::fs::create_dir_all(&garage), "another computer's folder");
    must(
        link::make_copy(
            &laptop,
            &elsewhere(2),
            &passphrase(),
            &garage.join("Linked collection.hoplodex"),
            &folder,
            "Laptop",
            "Garage laptop",
        ),
        "a copy still to be answered",
    );
    note(&laptop, "LK-2", "New grips fitted");
    // A change that conflicts with nothing, so *Settle* has one to show.
    let added = base("Smith & Wesson", "M&P 15", "LK-3", "5.56", RIFLE);
    must(firearm_ops::create_firearm(&laptop, &added, false, None), "a linked firearm");
    must(link::write(&laptop, &folder), "writing");
    note(&main, "LK-2", "Sights replaced");
    must(
        main.execute("UPDATE firearms SET finish = 'Cerakote' WHERE serial_number = 'LK-1'", []),
        "an unsent change",
    );
    let id = must(
        main.query_row("SELECT database_id FROM app_state", [], |r| r.get(0)),
        "the database id",
    );
    for conn in [main, laptop, cabin, old, workshop] {
        close(conn);
    }
    (id, folder)
}
