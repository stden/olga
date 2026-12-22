//! Exercise the same compiler Cargo runs, without changing global environment
//! variables or writing to the build directory.
include!(concat!(env!("CARGO_MANIFEST_DIR"), "/templates.rs"));
mod support;

use support::{TestDb, temp_dir};

#[test]
fn catalog_connection_prefers_the_explicit_reader_and_uses_a_local_file_last() {
    let dir = temp_dir("catalog-url");
    let file = dir.join("reader.url");
    let resolve = |values: &[(&str, &str)]| {
        catalog_url(
            |name| {
                values
                    .iter()
                    .find(|(key, _)| *key == name)
                    .map(|(_, v)| v.to_string())
            },
            &file,
        )
    };
    assert!(
        resolve(&[])
            .unwrap_err()
            .to_string()
            .contains("CATALOG_DATABASE_URL")
    );
    fs::write(&file, "local-reader\n").unwrap();
    let vars = [
        ("CATALOG_DATABASE_URL", "reader"),
        ("DATABASE_URL", "default"),
        ("TEST_DATABASE_URL", "test"),
    ];
    for (i, (_, expected)) in vars.iter().enumerate() {
        assert_eq!(resolve(&vars[i..]).unwrap(), *expected);
    }
    assert_eq!(resolve(&[]).unwrap().trim(), "local-reader");
    fs::remove_dir_all(dir).unwrap();
}

fn catalog() -> TestDb {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let db = rt.block_on(TestDb::new());
    rt.block_on(db.sql(include_str!("../../../data/catalog.sql")));
    db
}

#[test]
fn compiler_escapes_edited_copy_substitutes_all_fields_and_skips_identical_writes() {
    let db = catalog();
    let mut client = Client::connect(&db.url, NoTls).unwrap();
    let dir = temp_dir("edited-copy");
    let out = dir.join("bot_copy.rs");
    let reader = dir.join("reader.url");
    let build = |url: Option<&str>| compile(|_| url.map(str::to_owned), &reader, &out);
    assert!(build(None).is_err());
    assert!(!out.exists());
    build(Some(&format!("{}\n", db.url))).unwrap();
    let original = fs::read_to_string(&out).unwrap();
    client
        .batch_execute(
            "
        UPDATE site_meta SET telegram_url='https://t.me/ExampleContact';
        UPDATE site_copy SET value='Example' WHERE section='author' AND key='firstName';
        UPDATE site_copy SET value='Genitive' WHERE section='author' AND key='genitive';
        UPDATE site_copy SET value='Of' WHERE section='author' AND key='firstGenitive';
        UPDATE site_copy SET value='To' WHERE section='author' AND key='firstDative';
        INSERT INTO subscribers (chat_id) VALUES (103);
        INSERT INTO chat_history (chat_id, role, content, created_at_ms)
        VALUES (103, 'user', 'PRIVATE_SENTINEL', 1);
    ",
        )
        .unwrap();
    let template = "Добро \"пожаловать\"\n\\ {firstName} {firstDative} {firstGenitive} {genitive} {telegramUrl}";
    client
        .execute(
            "UPDATE site_copy SET value=$1 WHERE section='bot' AND key='HELP_REPLY'",
            &[&template],
        )
        .unwrap();
    generate(&db.url, &out).unwrap();
    let edited = fs::read_to_string(&out).unwrap();
    assert_ne!(original, edited);
    assert!(edited.contains(r#"pub const HELP_REPLY: &str = "Добро \"пожаловать\"\n\\ Example To Of Genitive https://t.me/ExampleContact";"#));
    assert!(!edited.contains("PRIVATE_SENTINEL"));
    let file = fs::File::options().write(true).open(&out).unwrap();
    file.set_modified(std::time::UNIX_EPOCH).unwrap();
    generate(&db.url, &out).unwrap();
    assert_eq!(
        file.metadata().unwrap().modified().unwrap(),
        std::time::UNIX_EPOCH
    );
    fs::remove_dir_all(dir).unwrap();
}

#[test]
fn compiler_preserves_previous_output_on_bad_settings_missing_tables_and_incomplete_copy() {
    let db = catalog();
    let mut client = Client::connect(&db.url, NoTls).unwrap();
    let dir = temp_dir("failed-copy");
    let out = dir.join("bot_copy.rs");
    fs::write(&out, "last successful build").unwrap();
    assert!(generate("invalid connection string", &out).is_err());
    let write = generate(&db.url, &dir).unwrap_err();
    assert_eq!(
        write.downcast_ref::<std::io::Error>().unwrap().kind(),
        std::io::ErrorKind::IsADirectory
    );
    for (section, key) in [
        ("bot", "HELP_REPLY"),
        ("author", "firstDative"),
        ("author", "firstGenitive"),
        ("author", "firstName"),
        ("author", "genitive"),
    ] {
        let deleted = client
            .query_one(
                "DELETE FROM site_copy WHERE section=$1 AND key=$2 RETURNING value",
                &[&section, &key],
            )
            .unwrap();
        let err = generate(&db.url, &out).unwrap_err();
        assert_eq!(
            err.to_string(),
            format!("Missing public catalog value {section}.{key}")
        );
        client
            .execute(
                "INSERT INTO site_copy (section, key, value) VALUES ($1, $2, $3)",
                &[&section, &key, &deleted.get::<_, &str>(0)],
            )
            .unwrap();
    }
    client
        .batch_execute("UPDATE site_copy SET value='  ' WHERE section='bot' AND key='HELP_REPLY'")
        .unwrap();
    assert_eq!(
        generate(&db.url, &out).unwrap_err().to_string(),
        "Missing public catalog value bot.HELP_REPLY"
    );
    client.batch_execute("UPDATE site_copy SET value='Help' WHERE section='bot' AND key='HELP_REPLY'; DELETE FROM site_meta").unwrap();
    assert_eq!(
        generate(&db.url, &out).unwrap_err().to_string(),
        "Missing public catalog value contact.telegramUrl"
    );
    client.batch_execute("DROP TABLE site_copy").unwrap();
    let err = generate(&db.url, &out).unwrap_err();
    assert_eq!(
        err.downcast_ref::<postgres::Error>().unwrap().code(),
        Some(&postgres::error::SqlState::UNDEFINED_TABLE)
    );
    assert_eq!(fs::read_to_string(&out).unwrap(), "last successful build");
    fs::remove_dir_all(dir).unwrap();
}
