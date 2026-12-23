use super::*;
use crate::cec::container::Timestamp;
use crate::cec::container::tests::{KEY, sample};
use crate::keys::TitleKey;
use std::fs;

const PLAZA: u32 = 0x0002_0800;
const OTHER: u32 = 0x0003_0600;

fn info(title: u32, key: &TitleKey) -> Vec<u8> {
    let mut b = vec![0u8; 0x60];
    b[..2].copy_from_slice(b"cc");
    b[4..8].copy_from_slice(&title.to_le_bytes());
    b[0x10..0x30].copy_from_slice(key);
    b
}

fn name(n: &str) -> Vec<u8> {
    n.encode_utf16()
        .flat_map(u16::to_le_bytes)
        .chain([0, 0])
        .collect()
}

fn image() -> Vec<u8> {
    let mut padded = sample(PLAZA, 2).as_bytes().to_vec();
    padded.resize(padded.len() + 0x40, 0);
    savefs::build(
        &[
            (0, "CEC"),
            (1, "00020800"),
            (2, "OutBox__"),
            (2, "InBox___"),
        ],
        &[
            (1, "MBoxList____", &[0x68, 0x68]),
            (2, "MBoxInfo____", &info(PLAZA, &KEY)),
            (2, "MBoxData.010", &name("Mii Plaza")),
            (3, "_out", sample(PLAZA, 1).as_bytes()),
            (4, "_in", &padded),
            (4, "_broken", b"\x60\x60junk"),
        ],
    )
}

#[test]
fn reads_a_save_image() {
    let src = source::read_save(&image()).unwrap();
    assert_eq!(
        src.titles,
        [source::TitleInfo {
            title: PLAZA,
            name: Some("Mii Plaza".into()),
            key: Some(KEY),
        }]
    );
    let found: Vec<_> = src
        .messages
        .iter()
        .map(|f| (f.container.message_id(), f.mailbox, f.path.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            (1, Some(Mailbox::Outbox), "CEC/00020800/OutBox__/_out"),
            (2, Some(Mailbox::Inbox), "CEC/00020800/InBox___/_in"),
        ]
    );
    assert_eq!(src.skipped.len(), 1);
}

#[test]
fn imports_once() {
    let d = tempfile::tempdir().unwrap();
    let mut store = Store::open(d.path()).unwrap();
    let src = source::read_save(&image()).unwrap();
    let got = import(&mut store, &src, None).unwrap();
    assert_eq!(
        (got.added, got.duplicates, got.titles.clone()),
        (2, 0, vec![PLAZA])
    );
    assert_eq!(store.title_key(PLAZA), Some(KEY));
    assert_eq!(store.title_name(PLAZA).as_deref(), Some("Mii Plaza"));
    assert_eq!(
        store
            .messages(Some(PLAZA), Some(Mailbox::Outbox))
            .unwrap()
            .len(),
        1
    );
    let again = import(&mut store, &src, None).unwrap();
    assert_eq!((again.added, again.duplicates), (0, 2));
}

#[test]
fn import_keeps_the_held_key() {
    let d = tempfile::tempdir().unwrap();
    let mut store = Store::open(d.path()).unwrap();
    let other = [9u8; 32];
    store.add_title(PLAZA, None, Some(&other), false).unwrap();
    let got = import(&mut store, &source::read_save(&image()).unwrap(), None).unwrap();
    assert_eq!(got.key_conflicts, [PLAZA]);
    assert_eq!(got.added, 0);
    assert_eq!(got.refused.len(), 2);
    assert_eq!(store.title_key(PLAZA), Some(other));
}

#[test]
fn delivers_into_a_cec_folder() {
    let d = tempfile::tempdir().unwrap();
    {
        let mut store = Store::open(d.path()).unwrap();
        store.add_title(PLAZA, None, Some(&KEY), false).unwrap();
    }
    let folder = CecFolder::open(d.path()).unwrap();
    assert_eq!(folder.path(), d.path().join("CEC"));
    let when = Timestamp::from_unix(1_700_000_000, 0);
    let msg = sample(PLAZA, 5);
    assert_eq!(folder.deliver(&msg, when, true).unwrap(), Delivery::Added);
    assert_eq!(folder.deliver(&msg, when, false).unwrap(), Delivery::Added);
    assert_eq!(
        folder.deliver(&msg, when, false).unwrap(),
        Delivery::Duplicate
    );
    assert_eq!(
        folder.deliver(&sample(OTHER, 6), when, false).unwrap(),
        Delivery::NoBox
    );
    let mut bad = sample(PLAZA, 7).as_bytes().to_vec();
    let n = bad.len();
    bad[n - 1] ^= 1;
    let bad = crate::cec::Container::parse(&bad).unwrap();
    assert_eq!(
        folder.deliver(&bad, when, false).unwrap(),
        Delivery::Invalid
    );

    let inbox = d.path().join("CEC/00020800/InBox___");
    let boxinfo = fs::read(inbox.join("BoxInfo_____")).unwrap();
    assert_eq!(boxinfo.len(), 0x20 + 0x70);
    assert_eq!(
        u32::from_le_bytes(boxinfo[0x14..0x18].try_into().unwrap()),
        1
    );
    let filed = fs::read(inbox.join(crate::store::message_file_name(5))).unwrap();
    assert_eq!(&filed[0x36..0x38], &[1, 1]);
    assert_eq!(&filed[..0x70], &boxinfo[0x20..]);
    let info = fs::read(d.path().join("CEC/00020800/MBoxInfo____")).unwrap();
    assert_eq!(&info[0x40..0x42], &[1, 1]);

    let back = source::read(d.path()).unwrap();
    assert_eq!(back.messages.len(), 1);
    assert_eq!(back.messages[0].mailbox, Some(Mailbox::Inbox));
    assert_eq!(back.titles[0].key, Some(KEY));
}

#[test]
fn writes_raw_files() {
    let d = tempfile::tempdir().unwrap();
    let paths = folder::write_raw(&[sample(PLAZA, 1), sample(OTHER, 2)], d.path()).unwrap();
    assert_eq!(paths.len(), 2);
    let back = source::read(d.path()).unwrap();
    assert_eq!(back.messages.len(), 2);
    assert_eq!(back.messages[0].mailbox, None);
}

#[test]
fn shares_the_outbox_as_a_zippass() {
    let d = tempfile::tempdir().unwrap();
    let mut from = Store::open(&d.path().join("from")).unwrap();
    let file = d.path().join("a.pass.zip");
    assert_eq!(zippass::write(&[], &file).unwrap(), 0);
    assert!(!file.exists());
    from.add_message(&sample(PLAZA, 1), Mailbox::Outbox, None, None)
        .unwrap();
    from.add_message(&sample(OTHER, 2), Mailbox::Outbox, None, None)
        .unwrap();
    from.add_message(&sample(PLAZA, 3), Mailbox::Inbox, None, None)
        .unwrap();
    let messages = zippass::shareable(&from, None).unwrap();
    assert_eq!(zippass::write(&messages, &file).unwrap(), 2);

    let src = read(&file).unwrap();
    assert!(src.shared && src.skipped.is_empty());
    let mut to = Store::open(&d.path().join("to")).unwrap();
    assert_eq!(import(&mut to, &src, None).unwrap().added, 2);
    let held = to.messages(None, Some(Mailbox::Inbox)).unwrap();
    assert_eq!(held.len(), 2);
    assert!(held.iter().any(|s| s.container == sample(OTHER, 2)));
    assert_eq!(import(&mut to, &src, None).unwrap().duplicates, 2);
}

#[test]
fn zippass_import_checks_entries_and_drops_nothing() {
    use std::io::Write;
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default();
    let mut good = sample(PLAZA, 100).as_bytes().to_vec();
    let at = good.len() - crate::cec::container::TRAILER_LEN - 1;
    good[at] ^= 1;
    let good = crate::cec::container::Container::parse(&good).unwrap();
    let good_name = crate::store::message_file_name(100);
    for (name, data) in [
        (format!("00020800/{good_name}"), good.as_bytes()),
        (format!("../{good_name}"), good.as_bytes()),
        (format!("00030600/{good_name}"), good.as_bytes()),
        ("00020800/_wrongname00".into(), good.as_bytes()),
        ("00020800/_big".into(), &vec![0x60; 0x20000][..]),
    ] {
        zip.start_file(name, options).unwrap();
        zip.write_all(data).unwrap();
    }
    let src = zippass::read(&zip.finish().unwrap().into_inner()).unwrap();
    assert_eq!((src.messages.len(), src.skipped.len()), (1, 4));

    let d = tempfile::tempdir().unwrap();
    let mut store = Store::open(d.path()).unwrap();
    for id in 0..crate::store::INBOX_MAX_MESSAGES as u64 {
        store
            .add_message(&sample(PLAZA, id), Mailbox::Inbox, None, None)
            .unwrap();
    }
    let got = import(&mut store, &src, None).unwrap();
    assert_eq!((got.added, got.refused.len()), (0, 1));
    assert_eq!(
        store.messages(None, None).unwrap().len(),
        crate::store::INBOX_MAX_MESSAGES
    );
}

#[test]
fn zippass_import_keeps_messages_that_share_an_id() {
    let d = tempfile::tempdir().unwrap();
    let mut store = Store::open(&d.path().join("store")).unwrap();
    let mut other = sample(PLAZA, 0).as_bytes().to_vec();
    let at = other.len() - crate::cec::container::TRAILER_LEN - 1;
    other[at] ^= 1;
    let other = crate::cec::container::Container::parse(&other).unwrap();
    for c in [sample(PLAZA, 0), other] {
        let file = d.path().join("one.pass.zip");
        zippass::write(&[c], &file).unwrap();
        let src = read(&file).unwrap();
        assert_eq!(import(&mut store, &src, None).unwrap().added, 1);
        assert_eq!(import(&mut store, &src, None).unwrap().duplicates, 1);
    }
    assert_eq!(store.messages(None, None).unwrap().len(), 2);
}
